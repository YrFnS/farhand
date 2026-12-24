use std::cell::{Cell, RefCell};
use std::time::Instant;

use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, SetForegroundWindow,
    WINDOW_EX_STYLE, WM_KEYDOWN, WM_KEYUP, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

use super::*;

#[test]
fn a_key_is_let_go_of_once_it_can_be() {
    let mut owed = Owed {
        keys: [Key::CONTROL_LEFT, Key::SHIFT_LEFT].into(),
        looked_after: false,
    };
    let (reachable, sent) = (Cell::new(false), RefCell::new(Vec::new()));
    let up = |key| {
        sent.borrow_mut().push(key);
        true
    };
    owed.settle(|| reachable.get(), up);
    assert_eq!((owed.keys.len(), sent.borrow().len()), (2, 0));

    // The window in front changes back while the first one is sent.
    reachable.set(true);
    let up_and_over = |key| {
        reachable.set(false);
        up(key)
    };
    owed.settle(|| reachable.get(), up_and_over);
    assert_eq!((owed.keys.len(), sent.borrow().len()), (2, 1));

    reachable.set(true);
    // Windows takes nothing.
    owed.settle(|| reachable.get(), |_| false);
    assert_eq!(owed.keys.len(), 2);
    owed.settle(|| reachable.get(), up);
    assert!(owed.keys.is_empty());
    assert_eq!(sent.borrow().len(), 3);
}

/// Whether the window in front, which is this thread's, gets such a message
/// within `time`.
fn comes(kind: u32, time: Duration) -> bool {
    let start = Instant::now();
    let mut message = MSG::default();
    while start.elapsed() < time {
        // SAFETY: the pointer is to a live place for one message.
        if unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == kind {
                return true;
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
    false
}

/// Nothing is in the way here, so only the noting is made up.
#[test]
#[ignore = "takes over the keyboard"]
fn nobody_has_to_press_it_again() {
    // SAFETY: no pointers but two texts that never go away.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("farhand test"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            50,
            50,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    // SAFETY: takes the window that was just made.
    _ = unsafe { SetForegroundWindow(window) };
    let key = Key::CONTROL_LEFT;
    let press = || {
        post::post(&[post::key(stroke(key).unwrap(), true)]).unwrap();
        assert!(comes(WM_KEYDOWN, Duration::from_secs(5)));
    };
    press();
    add(key);
    assert!(comes(WM_KEYUP, Duration::from_secs(5)), "it stayed down");

    // One that is held on purpose again stays.
    press();
    add(key);
    pressed(key);
    assert!(!comes(WM_KEYUP, SOON * 4));
    assert!(let_go(key));
    // SAFETY: the window is this thread's own.
    unsafe { DestroyWindow(window) }.unwrap();
}
