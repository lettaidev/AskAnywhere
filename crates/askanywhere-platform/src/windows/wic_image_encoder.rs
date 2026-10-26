//! Encodes a screen area for the AI (PNG, JPEG when PNG is too big) and for the popup's
//! thumbnail (JPEG) with Windows Imaging Component: no image crate needed. The area is
//! scaled once to the upload size; every attempt and the thumbnail reuse that. Scaled down,
//! never up. Logs nothing: the caller logs sizes.
//!
//! WIC's internal bitmaps and the memory stream are freed without zeroing (WIC offers no way
//! to); the results are zeroed-on-drop [`SensitiveImage`]s.

use std::fmt;

use askanywhere_core::SensitiveImage;
use askanywhere_core::sensitive_image::{
    ImageMediaType, MAX_UPLOAD_LONG_SIDE, THUMBNAIL_LONG_SIDE, fit_long_side, max_raw_bytes,
};
use windows::Win32::Foundation::{E_FAIL, E_OUTOFMEMORY};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
    GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR, IWICBitmapSource, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapEncoderNoCache, WICBitmapInterpolationModeHighQualityCubic,
};
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{IStream_Read, IStream_Reset, IStream_Size, SHCreateMemStream};
use windows::core::{GUID, Interface, PWSTR, w};
use zeroize::Zeroizing;

use super::screen_grab::ScreenFrame;

/// JPEG qualities tried, in order, when the PNG is over the upload limit.
const UPLOAD_JPEG_QUALITIES: [f32; 2] = [0.85, 0.6];
const THUMBNAIL_JPEG_QUALITY: f32 = 0.8;

#[derive(Debug)]
pub enum EncodeError {
    Wic(windows::core::Error),
    /// Even the smallest JPEG is over the upload limit.
    TooLarge,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wic(e) => write!(f, "image encoding failed: {e}"),
            Self::TooLarge => f.write_str("image too large to send"),
        }
    }
}

impl From<windows::core::Error> for EncodeError {
    fn from(e: windows::core::Error) -> Self {
        Self::Wic(e)
    }
}

/// A screen area ready to use: the image for the provider and the popup's preview.
pub struct EncodedArea {
    /// Long side ≤ `MAX_UPLOAD_LONG_SIDE`; PNG unless that is over the size limit.
    pub upload: SensitiveImage,
    /// JPEG, long side ≤ `THUMBNAIL_LONG_SIDE`.
    pub thumbnail: SensitiveImage,
}

#[derive(Clone, Copy)]
enum Format {
    Png,
    Jpeg(f32),
}

pub fn encode_area(frame: &ScreenFrame) -> Result<EncodedArea, EncodeError> {
    let _com = ComScope::enter();
    let factory = factory()?;
    let full = from_frame(&factory, frame)?;
    let upload_source = scaled(&factory, &full, MAX_UPLOAD_LONG_SIDE)?;
    let fits = |image: &SensitiveImage| image.len() <= max_raw_bytes();
    let mut upload = encode(&factory, &upload_source, Format::Png)?;
    for quality in UPLOAD_JPEG_QUALITIES {
        if fits(&upload) {
            break;
        }
        upload = encode(&factory, &upload_source, Format::Jpeg(quality))?;
    }
    if !fits(&upload) {
        return Err(EncodeError::TooLarge);
    }
    let thumbnail_source = scaled(&factory, &upload_source, THUMBNAIL_LONG_SIDE)?;
    let thumbnail = encode(
        &factory,
        &thumbnail_source,
        Format::Jpeg(THUMBNAIL_JPEG_QUALITY),
    )?;
    Ok(EncodedArea { upload, thumbnail })
}

fn factory() -> windows::core::Result<IWICImagingFactory> {
    // SAFETY: COM is initialised for this thread by the caller's `ComScope`.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// A WIC bitmap of the frame's pixels (WIC copies them).
fn from_frame(
    factory: &IWICImagingFactory,
    frame: &ScreenFrame,
) -> windows::core::Result<IWICBitmapSource> {
    let (width, height) = (frame.width(), frame.height());
    // SAFETY: `frame.bgra()` holds `height` rows of `width * 4` bytes.
    unsafe {
        factory
            .CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppBGR,
                width * 4,
                frame.bgra(),
            )?
            .cast()
    }
}

/// `source` with its long side fitted to `max`, computed once (cached), so later encodes
/// of it do not scale again; `source` itself when it already fits.
fn scaled(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    max: u32,
) -> windows::core::Result<IWICBitmapSource> {
    let (width, height) = size(source)?;
    let (out_w, out_h) = fit_long_side(width, height, max);
    if (out_w, out_h) == (width, height) {
        return Ok(source.clone());
    }
    // SAFETY: COM calls on interfaces created here.
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(
            source,
            out_w,
            out_h,
            WICBitmapInterpolationModeHighQualityCubic,
        )?;
        factory
            .CreateBitmapFromSource(&scaler, WICBitmapCacheOnLoad)?
            .cast()
    }
}

fn size(source: &IWICBitmapSource) -> windows::core::Result<(u32, u32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: writes two u32s.
    unsafe { source.GetSize(&mut width, &mut height)? };
    Ok((width, height))
}

fn encode(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    format: Format,
) -> windows::core::Result<SensitiveImage> {
    let (width, height) = size(source)?;
    let (container, media_type) = match format {
        Format::Png => (GUID_ContainerFormatPng, ImageMediaType::Png),
        Format::Jpeg(_) => (GUID_ContainerFormatJpeg, ImageMediaType::Jpeg),
    };
    // SAFETY: COM calls on interfaces created here; `name` and `property` outlive `Write`.
    unsafe {
        let stream = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
        let encoder = factory.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut target, mut options) = (None, None);
        encoder.CreateNewFrame(&mut target, &mut options)?;
        let target = target.ok_or(E_FAIL)?;
        if let (Format::Jpeg(quality), Some(options)) = (format, &options) {
            let name = w!("ImageQuality");
            let property = PROPBAG2 {
                pstrName: PWSTR(name.as_ptr().cast_mut()),
                ..Default::default()
            };
            options.Write(1, &property, &VARIANT::from(quality))?;
        }
        target.Initialize(options.as_ref())?;
        target.SetSize(width, height)?;
        // No alpha: the screen has none. WriteSource converts from the source's format.
        let mut pixel_format: GUID = GUID_WICPixelFormat24bppBGR;
        target.SetPixelFormat(&mut pixel_format)?;
        target.WriteSource(source, std::ptr::null())?;
        target.Commit()?;
        encoder.Commit()?;
        let len = u32::try_from(IStream_Size(&stream)?).map_err(|_| E_OUTOFMEMORY)?;
        IStream_Reset(&stream)?;
        let mut bytes = Zeroizing::new(vec![0u8; len as usize]);
        IStream_Read(&stream, bytes.as_mut_ptr().cast(), len)?;
        Ok(SensitiveImage::new(
            media_type,
            width,
            height,
            std::mem::take(&mut *bytes),
        ))
    }
}

/// COM for this thread while alive (multithreaded; a thread already in another mode keeps it).
struct ComScope(bool);

impl ComScope {
    fn enter() -> Self {
        // SAFETY: balanced by CoUninitialize in drop when it succeeded (S_OK or S_FALSE).
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful CoInitializeEx in `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
#[path = "wic_image_encoder_tests.rs"]
mod tests;
