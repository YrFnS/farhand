//! Hands events to Windows as if a mouse or a keyboard had made them.

use farhand_platform::Result;
use farhand_proto::PointerButton;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN,
    MOUSEEVENTF_XUP, MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SYSTEM_METRICS_INDEX, XBUTTON1, XBUTTON2,
};

use super::blocked;
use crate::geometry::{Rect, absolute};
use crate::keys::Stroke;

fn metric(index: SYSTEM_METRICS_INDEX) -> i32 {
    // SAFETY: takes a number and no pointer.
    unsafe { GetSystemMetrics(index) }
}

/// The rectangle around every screen.
pub fn desktop() -> Rect {
    Rect {
        x: metric(SM_XVIRTUALSCREEN),
        y: metric(SM_YVIRTUALSCREEN),
        width: metric(SM_CXVIRTUALSCREEN),
        height: metric(SM_CYVIRTUALSCREEN),
    }
}

/// Posts them in one go, so that nothing the person at the PC does lands
/// between two of them.
pub fn post(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: the slice holds whole `INPUT`s, each made below with the kind
    // that matches the field it filled, and the size is that of one.
    let taken = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if taken as usize == inputs.len() {
        Ok(())
    } else {
        Err(blocked::refused())
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                ..MOUSEINPUT::default()
            },
        },
    }
}

/// To a pixel of the desktop, untouched by the pointer's speed setting.
pub fn move_to((x, y): (i32, i32)) -> INPUT {
    let desktop = desktop();
    mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        absolute(x, desktop.x, desktop.width),
        absolute(y, desktop.y, desktop.height),
        0,
    )
}

/// As a hand moves a mouse, which Windows then speeds up by its settings.
pub fn move_by(dx: i32, dy: i32) -> INPUT {
    mouse(MOUSEEVENTF_MOVE, dx, dy, 0)
}

/// `amount` is 120 for a notch, positive for right and up, which is Windows'
/// way round.
pub fn wheel(sideways: bool, amount: i32) -> INPUT {
    let flags = if sideways {
        MOUSEEVENTF_HWHEEL
    } else {
        MOUSEEVENTF_WHEEL
    };
    // An unsigned field that Windows reads as signed.
    mouse(flags, 0, 0, amount.cast_unsigned())
}

/// The press and the release of a button, picked together so that the
/// release fits even if the setting below changes in between.
pub fn button(button: PointerButton) -> (INPUT, INPUT) {
    // With the buttons swapped in the settings Windows turns a left button
    // into a right one, a posted one too. `button` says what is meant to
    // happen, so the other one is posted.
    let swapped = metric(SM_SWAPBUTTON) != 0;
    let left = (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0);
    let right = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0);
    let (down, up, data) = match button {
        PointerButton::Left if swapped => right,
        PointerButton::Right if swapped => left,
        PointerButton::Left => left,
        PointerButton::Right => right,
        PointerButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        PointerButton::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, u32::from(XBUTTON1)),
        PointerButton::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, u32::from(XBUTTON2)),
    };
    (mouse(down, 0, 0, data), mouse(up, 0, 0, data))
}

pub fn key(stroke: Stroke, down: bool) -> INPUT {
    let mut event = KEYBDINPUT {
        wVk: VIRTUAL_KEY(stroke.code),
        wScan: stroke.scan,
        ..KEYBDINPUT::default()
    };
    if stroke.code == 0 {
        event.dwFlags |= KEYEVENTF_SCANCODE;
    }
    if stroke.extended {
        event.dwFlags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        event.dwFlags |= KEYEVENTF_KEYUP;
    }
    keyboard(event)
}

/// A character as itself, whatever the keyboard layout. One outside the first
/// 65536 is two halves, each pressed and released.
pub fn character(character: char) -> impl Iterator<Item = INPUT> {
    let mut units = [0; 2];
    let count = character.encode_utf16(&mut units).len();
    units.into_iter().take(count).flat_map(|unit| {
        [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| {
            keyboard(KEYBDINPUT {
                wScan: unit,
                dwFlags: flags,
                ..KEYBDINPUT::default()
            })
        })
    })
}

fn keyboard(event: KEYBDINPUT) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: event },
    }
}
