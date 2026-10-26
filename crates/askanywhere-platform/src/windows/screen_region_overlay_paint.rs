//! Drawing of the screen-area overlay: the frozen frame dimmed, the selection undimmed with
//! an accent border. The frame lives here (as is and dimmed) while the overlay is up; the
//! caller's copy is dropped, so a 3 × 4K desktop costs two screens of memory, not four.
//!
//! No back buffer: the selection and the dimmed bands around it never overlap, so each pixel
//! is painted once per repaint and dragging does not flicker.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateSolidBrush, DeleteObject, FrameRect, HBRUSH, HDC, SRCCOPY,
};

use super::gdi_dib_canvas::Canvas;
use super::screen_grab::{ScreenFrame, crop_pixels};
use super::screen_region_geometry::{ScreenRect, dim_bgr, subtract};

/// Width of the selection border, in physical pixels.
pub const BORDER: i32 = 2;
/// Selection border colour (the app's accent, `--accent` #4f46e5), as 0x00BBGGRR.
const BORDER_COLOR: COLORREF = COLORREF(0x00E5_464F);

pub struct OverlayCanvas {
    /// Where the frame sits on the virtual screen.
    bounds: ScreenRect,
    original: Canvas,
    dimmed: Canvas,
    border: HBRUSH,
}

impl OverlayCanvas {
    pub fn new(frame: &ScreenFrame) -> windows::core::Result<Self> {
        let (width, height) = (frame.width(), frame.height());
        let mut original = Canvas::new(width, height)?;
        original.pixels_mut().copy_from_slice(frame.bgra());
        let mut dimmed = Canvas::new(width, height)?;
        dimmed.pixels_mut().copy_from_slice(frame.bgra());
        dim_bgr(dimmed.pixels_mut());
        // SAFETY: creates a brush owned by this canvas, deleted in `drop`.
        let border = unsafe { CreateSolidBrush(BORDER_COLOR) };
        Ok(Self {
            bounds: frame.bounds(),
            original,
            dimmed,
            border,
        })
    }

    /// The frame inside `rect` (virtual-screen coordinates), clamped.
    pub fn crop(&self, rect: ScreenRect) -> Option<ScreenFrame> {
        crop_pixels(self.original.pixels(), self.bounds, rect)
    }

    /// Paints `dirty` of the window DC `hdc`; `selection` and `dirty` are client coordinates.
    pub fn paint(&self, hdc: HDC, dirty: RECT, selection: Option<ScreenRect>) {
        let dirty = ScreenRect {
            x: dirty.left,
            y: dirty.top,
            width: dirty.right - dirty.left,
            height: dirty.bottom - dirty.top,
        };
        let clear = selection.and_then(|s| s.intersect(dirty));
        let dimmed_parts = clear.map_or_else(|| vec![dirty], |clear| subtract(dirty, clear));
        // SAFETY: both canvases are alive for `self`'s lifetime and `hdc` is the caller's
        // paint DC; GDI clips blits to the bitmaps. A failed draw only leaves stale pixels.
        unsafe {
            for part in dimmed_parts {
                let _ = blit(hdc, self.dimmed.dc, part);
            }
            if let Some(clear) = clear {
                let _ = blit(hdc, self.original.dc, clear);
            }
            if let Some(selection) = selection {
                for inset in 0..BORDER {
                    let ring = rect(selection.inflate(BORDER - inset));
                    FrameRect(hdc, &ring, self.border);
                }
            }
        }
    }
}

impl Drop for OverlayCanvas {
    fn drop(&mut self) {
        if !self.border.is_invalid() {
            // SAFETY: the brush was created in `new` and is not selected into any DC.
            unsafe {
                let _ = DeleteObject(self.border.into());
            }
        }
    }
}

/// Copies `area` from `source` to the same place in `target`.
///
/// # Safety
/// Both DCs must be valid.
unsafe fn blit(target: HDC, source: HDC, area: ScreenRect) -> windows::core::Result<()> {
    // SAFETY: the caller guarantees both DCs.
    unsafe {
        BitBlt(
            target,
            area.x,
            area.y,
            area.width,
            area.height,
            Some(source),
            area.x,
            area.y,
            SRCCOPY,
        )
    }
}

fn rect(r: ScreenRect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
