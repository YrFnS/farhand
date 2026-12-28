//! The dark screen over a real desktop. What a monitor shows can't be asked
//! for, only where the cover is and that pictures leave it out.
#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "a test may stop at what is wrong")]

use std::io::Write as _;
use std::sync::mpsc::channel;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_windows::{Cover, use_real_pixels};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC, UpdateWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, FindWindowW, GetSystemMetrics, GetWindowRect,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SendMessageW, WM_CLOSE, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE, WindowFromPoint,
};
use windows::core::w;

fn cover() -> Option<HWND> {
    // SAFETY: the name is a constant that ends properly.
    unsafe { FindWindowW(w!("farhand dark screen"), None) }.ok()
}

fn eventually(what: &str, seen: impl Fn() -> bool) {
    let start = Instant::now();
    while !seen() {
        assert!(start.elapsed() < Duration::from_secs(5), "never: {what}");
        sleep(Duration::from_millis(20));
    }
}

/// As a picture of the whole desktop has it.
fn pixel(x: i32, y: i32) -> u32 {
    // SAFETY: the context is given back at once.
    unsafe {
        let screen = GetDC(None);
        let pixel = GetPixel(screen, x, y);
        ReleaseDC(None, screen);
        pixel.0
    }
}

const AT: (i32, i32) = (250, 200);

/// A light one, so that black would show.
struct Under(HWND);

impl Under {
    fn open() -> Self {
        // SAFETY: "Static" is a class every process has, and the rest is
        // numbers.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("Static"),
                w!("under it"),
                WS_POPUP | WS_VISIBLE,
                AT.0 - 50,
                AT.1 - 50,
                100,
                100,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // SAFETY: the window is this thread's own.
        _ = unsafe { UpdateWindow(window) };
        Self(window)
    }
}

impl Drop for Under {
    fn drop(&mut self) {
        // SAFETY: this thread made the window.
        _ = unsafe { DestroyWindow(self.0) };
    }
}

/// One test, since there is one desktop.
#[test]
fn it_covers_all_screens_and_isnt_in_the_way_or_in_pictures() {
    use_real_pixels();
    let under = Under::open();
    sleep(Duration::from_millis(300));
    let before = pixel(AT.0, AT.1);
    assert_ne!(before, 0, "it is black already");
    let (told, hears) = channel();
    let on_light = Box::new(move |why| told.send(why).unwrap());
    let dark = match Cover::open(on_light) {
        Ok(dark) => dark,
        // Wine can't leave a window out of pictures, and says so.
        Err(why) => {
            assert!(cover().is_none(), "it left a cover behind");
            assert!(std::env::var_os("CI").is_none(), "{why}");
            _ = writeln!(std::io::stderr(), "SKIPPED the cover: {why}");
            return;
        }
    };
    let window = cover().expect("the cover is there");
    let mut place = RECT::default();
    // SAFETY: the pointer is to a live record, and the rest takes numbers.
    let (wide, high) = unsafe {
        GetWindowRect(window, &raw mut place).unwrap();
        (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    assert_eq!(place.right - place.left, wide);
    assert_eq!(place.bottom - place.top, high);

    // A picture has what is under it, and so does a click.
    sleep(Duration::from_millis(300));
    assert_eq!(pixel(AT.0, AT.1), before);
    // SAFETY: takes numbers.
    let found = unsafe { WindowFromPoint(POINT { x: AT.0, y: AT.1 }) };
    assert_ne!(found, window, "it takes the clicks");

    drop(dark);
    assert!(cover().is_none(), "it stays");
    assert!(hears.recv().is_err(), "its end was no news");

    // Another program closes it.
    let (told, hears) = channel();
    let _dark = Cover::open(Box::new(move |why| told.send(why).unwrap())).unwrap();
    let window = cover().unwrap();
    // SAFETY: takes a handle and numbers.
    unsafe { SendMessageW(window, WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0))) };
    let why = hears.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(why.to_string().contains("closed"), "{why}");
    eventually("it goes", || cover().is_none());
    drop(under);
}
