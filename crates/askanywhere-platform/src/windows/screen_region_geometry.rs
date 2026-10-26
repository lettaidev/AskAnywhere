//! Pure geometry and pixel math for the screen-area overlay (no Win32 calls, fully unit
//! tested). Coordinates are physical pixels.

/// A rectangle in physical pixels: on the virtual screen (may be negative left of / above
/// the primary monitor) or in a frame's own coordinates, depending on the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenRect {
    pub fn right(self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// The overlapping part, or `None` when the two do not overlap.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        );
        (right > x && bottom > y).then_some(Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    /// Grown by `by` pixels on every side.
    pub fn inflate(self, by: i32) -> Self {
        Self {
            x: self.x - by,
            y: self.y - by,
            width: self.width + 2 * by,
            height: self.height + 2 * by,
        }
    }

    /// The smallest rectangle holding both.
    pub fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            width: self.right().max(other.right()) - x,
            height: self.bottom().max(other.bottom()) - y,
        }
    }
}

/// The rectangle spanned by a drag from `start` to `end`, whichever way the mouse went.
pub fn normalize_drag(start: (i32, i32), end: (i32, i32)) -> ScreenRect {
    let (x, y) = (start.0.min(end.0), start.1.min(end.1));
    ScreenRect {
        x,
        y,
        width: start.0.max(end.0) - x,
        height: start.1.max(end.1) - y,
    }
}

/// A drag too small to mean a region (a click or a slip): under 8 logical pixels on either
/// side at the monitor's `dpi`.
pub fn is_tiny(rect: ScreenRect, dpi: u32) -> bool {
    let min = i32::try_from(8 * dpi.max(96) / 96).unwrap_or(i32::MAX);
    rect.width < min || rect.height < min
}

/// What to repaint when the selection moves from `old` to `new`: both, plus the border drawn
/// around them.
pub fn repaint_rect(old: Option<ScreenRect>, new: ScreenRect, border: i32) -> ScreenRect {
    old.map_or(new, |old| old.union(new)).inflate(border)
}

/// The parts of `outer` not covered by `inner` (which lies inside it): up to four bands
/// (above, below, left, right), none overlapping, so each pixel is painted once.
pub fn subtract(outer: ScreenRect, inner: ScreenRect) -> Vec<ScreenRect> {
    let bands = [
        (outer.x, outer.y, outer.width, inner.y - outer.y),
        (
            outer.x,
            inner.bottom(),
            outer.width,
            outer.bottom() - inner.bottom(),
        ),
        (outer.x, inner.y, inner.x - outer.x, inner.height),
        (
            inner.right(),
            inner.y,
            outer.right() - inner.right(),
            inner.height,
        ),
    ];
    bands
        .into_iter()
        .filter(|&(_, _, width, height)| width > 0 && height > 0)
        .map(|(x, y, width, height)| ScreenRect {
            x,
            y,
            width,
            height,
        })
        .collect()
}

/// Halves the blue, green and red of 32-bit BGRA pixels (the dimmed backdrop); alpha is
/// left as is.
pub fn dim_bgr(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[0] /= 2;
        pixel[1] /= 2;
        pixel[2] /= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: i32, y: i32, width: i32, height: i32) -> ScreenRect {
        ScreenRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn drags_in_every_direction_give_the_same_rect() {
        let expected = rect(10, 20, 30, 40);
        for (start, end) in [
            ((10, 20), (40, 60)),
            ((40, 60), (10, 20)),
            ((40, 20), (10, 60)),
            ((10, 60), (40, 20)),
        ] {
            assert_eq!(normalize_drag(start, end), expected);
        }
        // A monitor left of / above the primary one has negative coordinates.
        assert_eq!(
            normalize_drag((-50, -10), (-1920, -1080)),
            rect(-1920, -1080, 1870, 1070)
        );
    }

    #[test]
    fn tiny_drags_scale_with_dpi() {
        assert!(is_tiny(rect(0, 0, 7, 100), 96));
        assert!(!is_tiny(rect(0, 0, 8, 8), 96));
        assert!(is_tiny(rect(0, 0, 11, 100), 144));
        assert!(!is_tiny(rect(0, 0, 12, 12), 144));
        assert!(is_tiny(rect(0, 0, 100, 15), 192));
        assert!(!is_tiny(rect(0, 0, 16, 16), 192));
        // An unknown DPI (0) counts as 96.
        assert!(!is_tiny(rect(0, 0, 8, 8), 0));
    }

    #[test]
    fn repaint_covers_old_new_and_border() {
        let old = rect(10, 10, 20, 20);
        let new = rect(5, 15, 40, 5);
        assert_eq!(repaint_rect(Some(old), new, 2), rect(3, 8, 44, 24));
        assert_eq!(repaint_rect(None, new, 2), rect(3, 13, 44, 9));
    }

    #[test]
    fn intersect_clamps_or_finds_nothing() {
        let bounds = rect(-100, 0, 200, 100);
        assert_eq!(
            bounds.intersect(rect(50, 50, 100, 100)),
            Some(rect(50, 50, 50, 50))
        );
        assert_eq!(bounds.intersect(rect(100, 0, 10, 10)), None);
        assert_eq!(bounds.intersect(bounds), Some(bounds));
    }

    #[test]
    fn subtract_leaves_disjoint_bands_covering_the_rest() {
        let outer = rect(0, 0, 10, 10);
        let bands = subtract(outer, rect(2, 3, 4, 5));
        assert_eq!(
            bands,
            [
                rect(0, 0, 10, 3),
                rect(0, 8, 10, 2),
                rect(0, 3, 2, 5),
                rect(6, 3, 4, 5)
            ]
        );
        let area: i32 = bands.iter().map(|b| b.width * b.height).sum();
        assert_eq!(area, 100 - 20);
        assert!(subtract(outer, outer).is_empty());
        assert_eq!(subtract(outer, rect(0, 0, 10, 4)), [rect(0, 4, 10, 6)]);
    }

    #[test]
    fn dimming_halves_colour_and_keeps_alpha_and_length() {
        let mut pixels = vec![200, 100, 51, 255, 1, 2, 3, 0];
        dim_bgr(&mut pixels);
        assert_eq!(pixels, [100, 50, 25, 255, 0, 1, 1, 0]);
    }
}
