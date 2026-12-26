use super::*;

#[test]
fn a_window_that_opens_later_is_put_above_the_others() {
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GWL_EXSTYLE, GetWindowLongW, MB_OK, MessageBoxW, PostMessageW, WM_CLOSE,
        WS_EX_TOPMOST,
    };
    use windows::core::w;

    let title = w!("farhand's test of a dialog");
    let shown = std::thread::spawn(move || {
        bring_next_dialog();
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: both texts are constants that end properly.
        unsafe {
            MessageBoxW(
                None,
                w!("Which file?"),
                w!("farhand's test of a dialog"),
                MB_OK,
            )
        };
    });
    let above = (0..100).any(|_| {
        std::thread::sleep(LOOK_EVERY);
        // SAFETY: the title is such a constant, and a window that is gone
        // gives zero.
        let style = unsafe {
            FindWindowW(None, title).map(|window| GetWindowLongW(window, GWL_EXSTYLE) as u32)
        };
        style.is_ok_and(|style| style & WS_EX_TOPMOST.0 != 0)
    });
    // SAFETY: as above.
    unsafe {
        let window = FindWindowW(None, title).unwrap();
        PostMessageW(
            Some(window),
            WM_CLOSE,
            Default::default(),
            Default::default(),
        )
        .unwrap();
    }
    shown.join().unwrap();
    assert!(above);
}
