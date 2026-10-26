//! Freeze-frame of the whole virtual screen (every monitor, physical pixels) for the
//! screen-area overlay, taken before any overlay window exists so it never shows itself.
//!
//! Pixels are user data: they live in zeroed-on-drop buffers, and `Debug` prints sizes only.

use std::fmt;

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Gdi::{BitBlt, CAPTUREBLT, GdiFlush, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};
use zeroize::Zeroizing;

use super::gdi_dib_canvas::Canvas;
use super::screen_region_geometry::ScreenRect;

/// Per-monitor DPI awareness (v2) for the current thread while alive, so screen metrics,
/// the grab and the overlay window all use physical pixels on every monitor. The app turns
/// it on for the process at start (tao), test binaries do not.
pub struct PerMonitorDpi(DPI_AWARENESS_CONTEXT);

impl PerMonitorDpi {
    pub fn enter() -> Self {
        // SAFETY: changes only this thread's DPI context; the previous one (null on failure)
        // is restored on drop.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PerMonitorDpi {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: restores the context this thread had before `enter`.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// A frozen picture: 32-bit BGRA rows, top-down, `width * 4` bytes each. `origin` is its
/// top-left corner on the virtual screen.
pub struct ScreenFrame {
    origin: (i32, i32),
    width: u32,
    height: u32,
    bgra: Zeroizing<Vec<u8>>,
}

impl ScreenFrame {
    /// `bgra` must hold exactly `width * height * 4` bytes.
    pub fn new(origin: (i32, i32), width: u32, height: u32, bgra: Vec<u8>) -> Option<Self> {
        (bgra.len() == width as usize * height as usize * 4).then(|| Self {
            origin,
            width,
            height,
            bgra: Zeroizing::new(bgra),
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Where the frame sits on the virtual screen, as a rectangle.
    pub fn bounds(&self) -> ScreenRect {
        ScreenRect {
            x: self.origin.0,
            y: self.origin.1,
            width: i32::try_from(self.width).unwrap_or(i32::MAX),
            height: i32::try_from(self.height).unwrap_or(i32::MAX),
        }
    }

    /// Raw pixels. Never pass them to a logger or error message.
    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    /// The part of the frame inside `rect` (virtual-screen coordinates), clamped to the
    /// frame; `None` when they do not overlap.
    pub fn crop(&self, rect: ScreenRect) -> Option<Self> {
        crop_pixels(&self.bgra, self.bounds(), rect)
    }
}

/// The part inside `rect` of the BGRA pixels `bgra` covering `bounds` (top-down rows of
/// `bounds.width * 4` bytes), clamped; `None` when they do not overlap.
pub(crate) fn crop_pixels(
    bgra: &[u8],
    bounds: ScreenRect,
    rect: ScreenRect,
) -> Option<ScreenFrame> {
    let part = bounds.intersect(rect)?;
    let (left, top) = ((part.x - bounds.x) as usize, (part.y - bounds.y) as usize);
    let (width, height) = (part.width as usize, part.height as usize);
    let stride = bounds.width as usize * 4;
    let mut out = Vec::with_capacity(width * height * 4);
    for row in top..top + height {
        let start = row * stride + left * 4;
        out.extend_from_slice(bgra.get(start..start + width * 4)?);
    }
    ScreenFrame::new((part.x, part.y), part.width as u32, part.height as u32, out)
}

impl fmt::Debug for ScreenFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<screen frame {}x{}>", self.width, self.height)
    }
}

/// Copies every monitor as it is now. Call before showing anything of our own.
pub fn grab_virtual_screen() -> windows::core::Result<ScreenFrame> {
    let _dpi = PerMonitorDpi::enter();
    // SAFETY: plain metric queries.
    let (x, y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let size = u32::try_from(width).ok().zip(u32::try_from(height).ok());
    let Some((w, h)) = size.filter(|&(w, h)| w > 0 && h > 0) else {
        return Err(E_FAIL.into());
    };
    let canvas = Canvas::new(w, h)?;
    // SAFETY: the screen DC is released right after the copy; the canvas DC holds a DIB of
    // exactly `width` × `height`. CAPTUREBLT includes layered windows (menus, tooltips).
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(E_FAIL.into());
        }
        let copied = BitBlt(
            canvas.dc,
            0,
            0,
            width,
            height,
            Some(screen),
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, screen);
        copied?;
        // GDI may batch drawing: finish it before reading the bits.
        let _ = GdiFlush();
    }
    ScreenFrame::new((x, y), w, h, canvas.pixels().to_vec()).ok_or_else(|| E_FAIL.into())
}

#[cfg(test)]
#[path = "screen_grab_tests.rs"]
mod tests;
