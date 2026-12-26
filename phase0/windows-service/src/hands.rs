//! The few things the trial presses. There is no Enter among them.

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, LASTINPUTINFO, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_1, VK_BACK,
    VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: whole records, each made below with the kind that fits.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) as usize == inputs.len() }
}

/// Down and up in one go, so that no key can stay down.
fn tap(key: VIRTUAL_KEY) -> bool {
    let half = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..KEYBDINPUT::default()
            },
        },
    };
    send(&[half(KEYBD_EVENT_FLAGS(0)), half(KEYEVENTF_KEYUP)])
}

pub fn space() -> bool {
    tap(VK_SPACE)
}

pub fn digit() -> bool {
    tap(VK_1)
}

/// The digit, and the space where that went into the field as well.
pub fn wipe() -> bool {
    (0..3).all(|_| tap(VK_BACK))
}

/// Goes to a spot where neither the clock page nor the sign-in has a button, a
/// quarter from the left and a third from the top, and clicks there once.
pub fn click() -> bool {
    let part = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                // Of 65535 across the first screen.
                dx: 16_384,
                dy: 21_845,
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
                ..MOUSEINPUT::default()
            },
        },
    };
    send(&[
        part(MOUSEEVENTF_MOVE),
        part(MOUSEEVENTF_LEFTDOWN),
        part(MOUSEEVENTF_LEFTUP),
    ])
}

/// Moves the pointer and back. Whether it moved.
pub fn nudge() -> bool {
    let by = |dx| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dwFlags: MOUSEEVENTF_MOVE,
                ..MOUSEINPUT::default()
            },
        },
    };
    let place = || {
        let mut place = POINT::default();
        // SAFETY: the pointer is to a live record.
        unsafe { GetCursorPos(&raw mut place) }.ok().map(|()| place)
    };
    // To the left where the right edge is in the way.
    [60, -60].into_iter().any(|dx| {
        let before = place();
        send(&[by(dx)]);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let after = place();
        send(&[by(-dx)]);
        before.is_some() && before != after
    })
}

/// When someone last touched the mouse or the keyboard, in Windows' own time.
pub fn last_touch() -> u32 {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the record is live and says its size.
    let _ = unsafe { GetLastInputInfo(&raw mut last) };
    last.dwTime
}
