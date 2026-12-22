//! Moves the real pointer and types for real, so these run only when asked:
//! `cargo test -p farhand-windows --test input -- --ignored --test-threads=1`
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test that stops says enough")]

mod window;

use farhand_platform::InputSink;
use farhand_proto::{InputEvent, Key, PointerButton, Screen, TouchPhase};
use farhand_windows::WindowsInput;
use window::{LEFT, TOP, Window, desktop, is_wine};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

fn open() -> (WindowsInput, Screen) {
    let desktop = desktop();
    let screen = desktop.screens().remove(0);
    assert!(screen.primary);
    (desktop.open_input(), screen)
}

fn pointer() -> (i32, i32) {
    let mut place = POINT::default();
    // SAFETY: the pointer is to a live place.
    unsafe { GetCursorPos(&raw mut place) }.unwrap();
    (place.x, place.y)
}

fn to(screen: &Screen, x: i32, y: i32) -> InputEvent {
    InputEvent::PointerTo {
        screen: screen.id,
        x: (x as f32 + 0.5) / screen.width as f32,
        y: (y as f32 + 0.5) / screen.height as f32,
    }
}

fn button(button: PointerButton, down: bool) -> InputEvent {
    InputEvent::Button { button, down }
}

fn key(key: Key, down: bool) -> InputEvent {
    InputEvent::Key { key, down }
}

fn is_down(code: u16) -> bool {
    // SAFETY: takes a number.
    unsafe { GetAsyncKeyState(i32::from(code)) < 0 }
}

/// A place as mouse messages carry it.
fn spot(x: i32, y: i32) -> isize {
    ((y as isize) << 16) | x as isize
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn the_pointer_lands_on_the_very_pixel() {
    let (mut input, screen) = open();
    let (width, height) = (screen.width as i32, screen.height as i32);
    for x in (0..width).step_by(7).chain([width - 1]) {
        let y = (x * 5 + 3) % height;
        input.send(&to(&screen, x, y)).unwrap();
        assert_eq!(pointer(), (x, y));
    }
    input
        .send(&InputEvent::PointerTo {
            screen: screen.id,
            x: 1.0,
            y: 1.0,
        })
        .unwrap();
    assert_eq!(pointer(), (width - 1, height - 1));
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn small_movements_add_up_and_stop_at_the_edge() {
    let (mut input, screen) = open();
    input.send(&to(&screen, 300, 300)).unwrap();
    for _ in 0..40 {
        let by = InputEvent::PointerBy { dx: 0.25, dy: -1.5 };
        input.send(&by).unwrap();
    }
    assert_eq!(pointer(), (310, 240));
    let far = InputEvent::PointerBy { dx: -1e9, dy: -1e9 };
    input.send(&far).unwrap();
    assert_eq!(pointer(), (0, 0));
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn each_button_clicks_where_the_pointer_is() {
    let (mut input, screen) = open();
    let window = Window::open();
    let buttons = [
        (PointerButton::Left, WM_LBUTTONDOWN, WM_LBUTTONUP, 0),
        (PointerButton::Right, WM_RBUTTONDOWN, WM_RBUTTONUP, 0),
        (PointerButton::Middle, WM_MBUTTONDOWN, WM_MBUTTONUP, 0),
        (PointerButton::Back, WM_XBUTTONDOWN, WM_XBUTTONUP, 1),
        (PointerButton::Forward, WM_XBUTTONDOWN, WM_XBUTTONUP, 2),
    ];
    for (i, (which, down, up, number)) in (0..).zip(buttons) {
        let (x, y) = (31 + i * 57, 17 + i * 40);
        input.send(&to(&screen, LEFT + x, TOP + y)).unwrap();
        input.send(&button(which, true)).unwrap();
        input.send(&button(which, false)).unwrap();
        // A release nobody asked for does nothing.
        input.send(&button(which, false)).unwrap();
        let got = window.got_only(&[down, up]);
        let kinds: Vec<u32> = got.iter().map(|message| message.kind).collect();
        assert_eq!(kinds, [down, up], "{which:?}");
        for message in got {
            assert_eq!(message.second, spot(x, y), "{which:?}");
            assert_eq!(message.first >> 16, number, "{which:?}");
        }
    }
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn the_wheel_turns_both_ways_and_keeps_fractions() {
    let (mut input, screen) = open();
    let window = Window::open();
    input.send(&to(&screen, LEFT + 50, TOP + 50)).unwrap();
    let mut turned = |dx, dy| -> Vec<(u32, i16)> {
        input.send(&InputEvent::Scroll { dx, dy }).unwrap();
        let got = window.got_only(&[WM_MOUSEWHEEL, WM_MOUSEHWHEEL]);
        let amount = |first: usize| (first >> 16) as u16 as i16;
        got.iter().map(|m| (m.kind, amount(m.first))).collect()
    };
    assert_eq!(turned(0.0, 1.0), [(WM_MOUSEWHEEL, -120)]);
    assert_eq!(turned(0.0, -2.0), [(WM_MOUSEWHEEL, 240)]);
    assert_eq!(turned(1.0, 0.0), [(WM_MOUSEHWHEEL, 120)]);
    assert_eq!(turned(0.0, 0.005), []);
    assert_eq!(turned(0.0, 0.005), [(WM_MOUSEWHEEL, -1)]);
}

/// The number and the flag that programs see have to be those of the key
/// itself, whatever the layout.
#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn every_key_arrives_as_itself() {
    let (mut input, _) = open();
    let window = Window::open();
    // These do something of their own to the desktop or to the keys after.
    let left_out = [Key::META_LEFT, Key::META_RIGHT, Key::PRINT_SCREEN];
    let locks = [Key::CAPS_LOCK, Key::NUM_LOCK, Key::SCROLL_LOCK];
    let mut seen = std::collections::HashMap::new();
    for (name, which) in Key::NAMED {
        if left_out.contains(which) {
            continue;
        }
        // Twice for a key that switches something, so that it is off again.
        for _ in 0..if locks.contains(which) { 2 } else { 1 } {
            input.send(&key(*which, true)).unwrap();
            input.send(&key(*which, false)).unwrap();
        }
        let got = window.got();
        let find = |kinds: [u32; 2]| got.iter().find(|m| kinds.contains(&m.kind));
        let down = find([WM_KEYDOWN, WM_SYSKEYDOWN]).unwrap_or_else(|| panic!("{name}: {got:?}"));
        let up = find([WM_KEYUP, WM_SYSKEYUP]).unwrap_or_else(|| panic!("{name}: {got:?}"));
        // The key's number in 8 bits, then the flag for an extended one.
        let place = |second: isize| (second >> 16) & 0x1FF;
        assert_eq!(place(down.second), place(up.second), "{name}");
        if is_wine() && down.first == 0 {
            continue;
        }
        let twin = seen.insert((down.first, place(down.second)), name);
        assert_eq!(twin, None, "{name}");
        let code = match *name {
            letter if letter.len() == 1 => letter.as_bytes()[0].into(),
            digit if digit.starts_with("DIGIT_") => digit.as_bytes()[6].into(),
            "ENTER" | "NUMPAD_ENTER" => 0x0D,
            "PAUSE" => 0x13,
            "NUM_LOCK" => 0x90,
            "HOME" => 0x24,
            "ARROW_LEFT" => 0x25,
            "DELETE" => 0x2E,
            "CONTEXT_MENU" => 0x5D,
            "F1" => 0x70,
            "F12" => 0x7B,
            "SHIFT_LEFT" | "SHIFT_RIGHT" => 0x10,
            _ => continue,
        };
        assert_eq!(down.first, code, "{name}");
    }
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn text_in_any_script_is_typed() {
    let (mut input, _) = open();
    let window = Window::open();
    let text = "Hi ß مرحبا 漢 🎉👍🏽\r\nend\n";
    let long = "طويل🎉".repeat(150);
    for text in [text, &long] {
        input.send(&InputEvent::Text(text.into())).unwrap();
        let got = window.got_only(&[WM_CHAR]);
        let units: Vec<u16> = got.iter().map(|m| m.first as u16).collect();
        // Enter is a key, and see `is_wine`.
        let enter = if is_wine() { "" } else { "\r" };
        let want = text.replace("\r\n", enter).replace('\n', enter);
        assert_eq!(String::from_utf16(&units).unwrap(), want);
    }
}

#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn whatever_is_held_is_let_go_of() {
    let window = Window::open();
    for by_dropping in [true, false] {
        let (mut input, screen) = open();
        input.send(&to(&screen, LEFT + 9, TOP + 9)).unwrap();
        input.send(&key(Key::SHIFT_LEFT, true)).unwrap();
        input.send(&key(Key::X, true)).unwrap();
        input.send(&button(PointerButton::Left, true)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(is_down(VK_LBUTTON.0));
        assert!(is_down(VK_SHIFT.0) || is_wine());
        if by_dropping {
            drop(input);
        } else {
            input.send(&InputEvent::ReleaseAll).unwrap();
        }
        assert!(!is_down(VK_LBUTTON.0));
        assert!(!is_down(VK_SHIFT.0) && !is_down(u16::from(b'X')));
        let up = window.got_only(&[WM_KEYUP, WM_LBUTTONUP]);
        assert_eq!(up.len(), 3);
    }
}

/// Real touches wherever Windows has them. Elsewhere, as under Wine, one
/// finger is the mouse, and that is what this sees.
#[test]
#[ignore = "takes over the mouse and the keyboard"]
fn a_finger_presses_drags_and_lifts() {
    let (mut input, screen) = open();
    let window = Window::open();
    let touch = |id, phase, x: i32, y: i32| InputEvent::Touch {
        id,
        phase,
        screen: screen.id,
        x: (LEFT + x) as f32 / screen.width as f32,
        y: (TOP + y) as f32 / screen.height as f32,
    };
    for event in [
        touch(4, TouchPhase::Down, 40, 30),
        touch(5, TouchPhase::Down, 200, 200),
        touch(4, TouchPhase::Move, 80, 60),
        touch(5, TouchPhase::Up, 200, 200),
        touch(4, TouchPhase::Up, 0, 0),
    ] {
        input.send(&event).unwrap();
    }
    let got = window.got_only(&[WM_LBUTTONDOWN, WM_LBUTTONUP]);
    let got: Vec<_> = got.iter().map(|m| (m.kind, m.second)).collect();
    assert_eq!(
        got,
        [(WM_LBUTTONDOWN, spot(40, 30)), (WM_LBUTTONUP, spot(80, 60))]
    );
}

#[test]
fn what_makes_no_sense_is_an_error() {
    let (mut input, screen) = open();
    let nowhere = InputEvent::PointerTo {
        screen: farhand_proto::ScreenId(99),
        x: 0.0,
        y: 0.0,
    };
    assert!(input.send(&nowhere).is_err());
    // The same again so soon is kept quiet.
    let nonsense = InputEvent::PointerTo {
        screen: screen.id,
        x: f32::NAN,
        y: 0.0,
    };
    assert_eq!(input.send(&nonsense), Ok(()));
    for unknown in [
        key(Key(0x7FFF), true),
        InputEvent::System(farhand_proto::SystemKey::SecureAttention),
    ] {
        assert!(input.send(&unknown).is_err());
        assert!(input.send(&unknown).is_err());
    }
}
