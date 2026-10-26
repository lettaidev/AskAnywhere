use super::*;

/// 4×3 frame at (-4, 10) whose pixel (col, row) is `[col, row, 7, 255]`.
fn frame() -> ScreenFrame {
    let bgra = (0..3u8)
        .flat_map(|row| (0..4u8).flat_map(move |col| [col, row, 7, 255]))
        .collect();
    ScreenFrame::new((-4, 10), 4, 3, bgra).unwrap()
}

#[test]
fn crop_copies_exact_rows() {
    let rect = ScreenRect {
        x: -3,
        y: 11,
        width: 2,
        height: 2,
    };
    let part = frame().crop(rect).unwrap();
    assert_eq!((part.width(), part.height()), (2, 2));
    assert_eq!(part.bounds(), rect);
    assert_eq!(
        part.bgra(),
        [1, 1, 7, 255, 2, 1, 7, 255, 1, 2, 7, 255, 2, 2, 7, 255]
    );
}

#[test]
fn crop_is_clamped_to_the_frame_or_empty() {
    let part = frame()
        .crop(ScreenRect {
            x: -1,
            y: 12,
            width: 50,
            height: 50,
        })
        .unwrap();
    assert_eq!((part.width(), part.height()), (1, 1));
    assert_eq!(part.bgra(), [3, 2, 7, 255]);
    assert!(
        frame()
            .crop(ScreenRect {
                x: 0,
                y: 10,
                width: 5,
                height: 5
            })
            .is_none()
    );
}

#[test]
fn debug_shows_size_only_and_sizes_are_checked() {
    assert_eq!(format!("{:?}", frame()), "<screen frame 4x3>");
    assert!(ScreenFrame::new((0, 0), 2, 2, vec![0; 15]).is_none());
}

#[test]
#[ignore = "needs an interactive desktop"]
fn grabs_the_whole_virtual_screen() {
    let frame = grab_virtual_screen().unwrap();
    let _dpi = PerMonitorDpi::enter();
    // SAFETY: plain metric queries.
    let (w, h) = unsafe {
        (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    assert_eq!((frame.width() as i32, frame.height() as i32), (w, h));
}
