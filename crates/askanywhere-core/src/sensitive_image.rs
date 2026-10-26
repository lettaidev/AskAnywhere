//! `SensitiveImage`: an encoded picture of the user's screen (a screen area they selected).
//!
//! Like [`crate::SensitiveText`], `Debug` prints only the media type, size and byte count,
//! so a screenshot can never leak into logs, panics or error messages by formatting. No
//! `Display` and no serde: the bytes leave only through the explicit accessors below. The
//! bytes are zeroed when the last copy is dropped.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use secrecy::zeroize::Zeroizing;

/// Longest side of the image sent to the provider (Anthropic's documented sweet spot: larger
/// images are downscaled by the server anyway, at extra latency).
pub const MAX_UPLOAD_LONG_SIDE: u32 = 1568;
/// Longest side of the popup's thumbnail.
pub const THUMBNAIL_LONG_SIDE: u32 = 480;
/// Largest base64 image accepted by every supported API (Anthropic: 5 MB on some hosts).
pub const MAX_UPLOAD_BASE64_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageMediaType {
    Png,
    Jpeg,
}

impl ImageMediaType {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SensitiveImage {
    media_type: ImageMediaType,
    width: u32,
    height: u32,
    bytes: Zeroizing<Vec<u8>>,
}

impl SensitiveImage {
    /// `bytes`: the encoded file (PNG or JPEG) of `width` × `height` pixels.
    pub fn new(media_type: ImageMediaType, width: u32, height: u32, bytes: Vec<u8>) -> Self {
        Self {
            media_type,
            width,
            height,
            bytes: Zeroizing::new(bytes),
        }
    }

    pub fn media_type(&self) -> ImageMediaType {
        self.media_type
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Encoded size in bytes. Safe to log.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Raw encoded bytes. Never pass them to a logger or error message.
    pub fn expose_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes as standard base64 (Anthropic image source).
    pub fn base64(&self) -> Zeroizing<String> {
        Zeroizing::new(STANDARD.encode(&*self.bytes))
    }

    /// `data:<mime>;base64,<bytes>` (OpenAI `image_url`, the popup's thumbnail).
    pub fn data_url(&self) -> Zeroizing<String> {
        let base64 = self.base64();
        // Sized up front: a growing buffer would leave unzeroed copies behind as it moves.
        let mime = self.media_type.mime();
        let mut url = Zeroizing::new(String::with_capacity(
            "data:;base64,".len() + mime.len() + base64.len(),
        ));
        url.push_str("data:");
        url.push_str(mime);
        url.push_str(";base64,");
        url.push_str(&base64);
        url
    }
}

impl fmt::Debug for SensitiveImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.media_type {
            ImageMediaType::Png => "png",
            ImageMediaType::Jpeg => "jpeg",
        };
        write!(
            f,
            "<image {kind} {}x{} bytes={}>",
            self.width,
            self.height,
            self.bytes.len()
        )
    }
}

/// Largest encoded (raw) image whose base64 fits [`MAX_UPLOAD_BASE64_BYTES`].
pub const fn max_raw_bytes() -> usize {
    MAX_UPLOAD_BASE64_BYTES / 4 * 3
}

/// `width` × `height` scaled down (never up) so the longer side is at most `max`, keeping
/// the aspect ratio; each side stays at least 1 pixel.
pub fn fit_long_side(width: u32, height: u32, max: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= max || long == 0 {
        return (width.max(1), height.max(1));
    }
    let scale = |side: u32| {
        let scaled = (u64::from(side) * u64::from(max) + u64::from(long) / 2) / u64::from(long);
        u32::try_from(scaled).unwrap_or(max).max(1)
    };
    (scale(width), scale(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANARY: &[u8] = b"CANARY-9e1b screen pixels";

    fn image() -> SensitiveImage {
        SensitiveImage::new(ImageMediaType::Png, 1280, 720, CANARY.to_vec())
    }

    #[test]
    fn debug_never_contains_the_bytes() {
        let image = image();
        let encoded = STANDARD.encode(CANARY);
        for rendered in [
            format!("{image:?}"),
            format!("{image:#?}"),
            format!("{:?}", Some(&image)),
            format!("{:?}", vec![image.clone()]),
        ] {
            assert!(!rendered.contains("CANARY"), "leaked: {rendered}");
            assert!(!rendered.contains(&encoded), "leaked: {rendered}");
            assert!(
                rendered.contains("<image png 1280x720 bytes=25>"),
                "unexpected: {rendered}"
            );
        }
    }

    #[test]
    fn data_url_names_the_media_type() {
        assert!(image().data_url().starts_with("data:image/png;base64,"));
        let jpeg = SensitiveImage::new(ImageMediaType::Jpeg, 1, 1, vec![1, 2, 3]);
        assert_eq!(jpeg.data_url().as_str(), "data:image/jpeg;base64,AQID");
        assert_eq!(jpeg.base64().as_str(), "AQID");
    }

    #[test]
    fn long_side_is_fitted_without_upscaling() {
        let max = MAX_UPLOAD_LONG_SIDE;
        assert_eq!(fit_long_side(3000, 1000, max), (1568, 523));
        assert_eq!(fit_long_side(1000, 3000, max), (523, 1568));
        assert_eq!(fit_long_side(800, 600, max), (800, 600));
        assert_eq!(fit_long_side(10000, 1, max), (1568, 1));
        assert_eq!(fit_long_side(0, 0, max), (1, 1));
    }

    #[test]
    fn raw_limit_fits_the_base64_limit() {
        assert_eq!(max_raw_bytes(), 3_932_160);
        let base64_len = |raw: usize| raw.div_ceil(3) * 4;
        assert!(base64_len(max_raw_bytes()) <= MAX_UPLOAD_BASE64_BYTES);
        assert!(base64_len(max_raw_bytes() + 1) > MAX_UPLOAD_BASE64_BYTES);
    }
}
