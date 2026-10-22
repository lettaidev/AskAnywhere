//! Popup placement: below-right of an anchor (text caret or mouse cursor), kept inside the
//! monitor work area.

use tauri::{AppHandle, Runtime, WebviewWindow};

/// Gap between anchor and popup corner, physical px.
const ANCHOR_OFFSET: i32 = 12;

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Below-right of the anchor; flips above/left when it would overflow, then clamps so the
/// popup stays inside the work area (top-left wins if the popup is larger than the area).
pub fn clamp_popup_position(anchor: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32) {
    let (w, h) = size;
    let mut x = anchor.0 + ANCHOR_OFFSET;
    let mut y = anchor.1 + ANCHOR_OFFSET;
    if x + w > area.x + area.width {
        x = anchor.0 - ANCHOR_OFFSET - w;
    }
    if y + h > area.y + area.height {
        y = anchor.1 - ANCHOR_OFFSET - h;
    }
    let x = x.min(area.x + area.width - w).max(area.x);
    let y = y.min(area.y + area.height - h).max(area.y);
    (x, y)
}

/// Popup position near `anchor` (physical screen px; the mouse cursor when `None`),
/// clamped to that monitor's work area. The window size includes the title bar and frame.
pub fn popup_position<R: Runtime>(
    app: &AppHandle<R>,
    window: &WebviewWindow<R>,
    anchor: Option<(i32, i32)>,
) -> Option<(i32, i32)> {
    let anchor = match anchor {
        Some(point) => point,
        None => {
            let cursor = app.cursor_position().ok()?;
            (cursor.x as i32, cursor.y as i32)
        }
    };
    let monitor = app
        .monitor_from_point(f64::from(anchor.0), f64::from(anchor.1))
        .ok()??;
    let size = window.outer_size().ok()?;
    // On a monitor with another DPI, tao resizes the window after the move (WM_DPICHANGED),
    // so clamp with the size it will have there.
    let dpi_ratio = monitor.scale_factor() / window.scale_factor().ok()?;
    let area = monitor.work_area();
    Some(clamp_popup_position(
        anchor,
        (
            (f64::from(size.width) * dpi_ratio).round() as i32,
            (f64::from(size.height) * dpi_ratio).round() as i32,
        ),
        Rect {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width as i32,
            height: area.size.height as i32,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::{Rect, clamp_popup_position};

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    #[test]
    fn places_below_right_of_cursor() {
        assert_eq!(
            clamp_popup_position((100, 100), (420, 320), AREA),
            (112, 112)
        );
    }

    #[test]
    fn flips_above_left_near_bottom_right_edge() {
        assert_eq!(
            clamp_popup_position((1900, 1000), (420, 320), AREA),
            (1900 - 12 - 420, 1000 - 12 - 320)
        );
    }

    #[test]
    fn stays_inside_secondary_monitor_with_negative_origin() {
        let left = Rect {
            x: -1280,
            y: 0,
            width: 1280,
            height: 984,
        };
        assert_eq!(
            clamp_popup_position((-1275, 5), (420, 320), left),
            (-1263, 17)
        );
        assert_eq!(
            clamp_popup_position((-5, 980), (420, 320), left),
            (-437, 648)
        );
    }

    #[test]
    fn oversized_popup_pins_to_top_left() {
        let tiny = Rect {
            x: 0,
            y: 0,
            width: 300,
            height: 200,
        };
        assert_eq!(clamp_popup_position((10, 10), (420, 320), tiny), (0, 0));
    }
}
