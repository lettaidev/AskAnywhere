use windows::Win32::Graphics::Imaging::WICDecodeMetadataCacheOnDemand;

use super::*;

/// `width` × `height` BGRA frame filled by `pixel(x, y)`.
fn frame(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> ScreenFrame {
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            bgra.extend_from_slice(&pixel(x, y));
        }
    }
    ScreenFrame::new((0, 0), width, height, bgra).unwrap()
}

fn gradient(width: u32, height: u32) -> ScreenFrame {
    frame(width, height, |x, y| {
        [(x % 256) as u8, (y % 256) as u8, 128, 255]
    })
}

/// Size of an encoded image, read back with WIC.
fn decoded_size(image: &SensitiveImage) -> (u32, u32) {
    let _com = ComScope::enter();
    // SAFETY: COM calls on interfaces created here; the stream copies the bytes.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let stream = SHCreateMemStream(Some(image.expose_bytes())).unwrap();
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .unwrap();
        let (mut width, mut height) = (0, 0);
        decoder
            .GetFrame(0)
            .unwrap()
            .GetSize(&mut width, &mut height)
            .unwrap();
        (width, height)
    }
}

/// xorshift noise: neither PNG nor JPEG can compress it much.
fn noise(size: u32) -> ScreenFrame {
    frame(size, size, |x, y| {
        let mut v = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) | 1;
        v ^= v << 13;
        v ^= v >> 17;
        v ^= v << 5;
        let [a, b, c, _] = v.to_le_bytes();
        [a, b, c, 255]
    })
}

#[test]
fn large_area_is_scaled_to_the_upload_size_as_png_with_a_small_thumbnail() {
    let area = encode_area(&gradient(2000, 1000)).unwrap();
    let upload = &area.upload;
    assert_eq!(upload.media_type(), ImageMediaType::Png);
    assert!(upload.expose_bytes().starts_with(&[0x89, b'P', b'N', b'G']));
    assert_eq!((upload.width(), upload.height()), (1568, 784));
    assert_eq!(decoded_size(upload), (1568, 784));
    assert_eq!(area.thumbnail.media_type(), ImageMediaType::Jpeg);
    assert!(area.thumbnail.expose_bytes().starts_with(&[0xFF, 0xD8]));
    assert_eq!(decoded_size(&area.thumbnail), (480, 240));
}

#[test]
fn small_area_is_never_upscaled() {
    let area = encode_area(&gradient(300, 200)).unwrap();
    assert_eq!(decoded_size(&area.upload), (300, 200));
    assert_eq!(decoded_size(&area.thumbnail), (300, 200));
}

#[test]
fn incompressible_area_falls_back_to_jpeg_within_the_limit() {
    let area = encode_area(&noise(1568)).unwrap();
    let upload = &area.upload;
    assert_eq!(upload.media_type(), ImageMediaType::Jpeg);
    assert!(upload.expose_bytes().starts_with(&[0xFF, 0xD8]));
    assert!(upload.len() <= max_raw_bytes());
    assert_eq!(decoded_size(upload), (1568, 1568));
}

#[test]
fn jpeg_quality_setting_takes_effect() {
    let _com = ComScope::enter();
    let factory = factory().unwrap();
    let source = from_frame(&factory, &noise(400)).unwrap();
    let high = encode(&factory, &source, Format::Jpeg(0.85)).unwrap();
    let low = encode(&factory, &source, Format::Jpeg(0.6)).unwrap();
    assert!(low.len() < high.len(), "{} vs {}", low.len(), high.len());
}
