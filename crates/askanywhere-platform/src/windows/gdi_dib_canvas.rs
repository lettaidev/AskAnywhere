//! A GDI memory DC holding a 32-bit top-down DIB whose pixels are readable and writable
//! directly (screen grab, overlay drawing). The pixels are zeroed before they are freed.

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use zeroize::Zeroize;

/// A memory DC with a 32-bit top-down DIB of its own selected, whose bits are readable
/// directly. Zeroes the bits before freeing them.
pub(crate) struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    len: usize,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> windows::core::Result<Self> {
        let (w, h) = (
            i32::try_from(width).map_err(|_| E_FAIL)?,
            i32::try_from(height).map_err(|_| E_FAIL)?,
        );
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative: top-down rows, like `ScreenFrame`.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: `info` describes a 32-bpp DIB; GDI allocates the bits and returns them in
        // `bits`. Every object created here is released in `drop` (or below on failure).
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() || bits.is_null() {
                let _ = DeleteObject(bitmap.into());
                if !dc.is_invalid() {
                    let _ = DeleteDC(dc);
                }
                return Err(E_FAIL.into());
            }
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                len: width as usize * height as usize * 4,
            })
        }
    }

    pub fn pixels(&self) -> &[u8] {
        // SAFETY: `bits` points at the DIB's `len` bytes, alive until `drop`.
        unsafe { std::slice::from_raw_parts(self.bits, self.len) }
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as `pixels`; `&mut self` makes this the only access.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // Finish any batched drawing first, so nothing writes pixels back after zeroing.
        // SAFETY: no arguments; flushes this thread's GDI batch.
        let _ = unsafe { GdiFlush() };
        self.pixels_mut().zeroize();
        // SAFETY: undoes `new` in reverse order; the handles are owned by this canvas.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
