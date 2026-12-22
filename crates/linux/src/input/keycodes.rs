//! Linux's own numbers for keys, from `linux/input-event-codes.h`.

use farhand_proto::{Key, SystemKey};

pub const ENTER: u32 = 28;
pub const TAB: u32 = 15;
pub const SPACE: u32 = 57;

/// By usage number, from `Key::A` on.
const ROW: [u8; 98] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, // A to M
    49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44, // N to Z
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11, // 1 to 0
    28, 1, 14, 15, 57, // enter, escape, backspace, tab, space
    12, 13, 26, 27, 43, // minus, equal, brackets, backslash
    43, // the key ISO keyboards have there
    39, 40, 41, 51, 52, 53, // semicolon to slash
    58, // caps lock
    59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88, // F1 to F12
    99, 70, 119, // print screen, scroll lock, pause
    110, 102, 104, 111, 107, 109, // insert to page down
    106, 105, 108, 103, // right, left, down, up
    69, 98, 55, 74, 78, 96, // num lock, / * - + enter
    79, 80, 81, 75, 76, 77, 71, 72, 73, 82, 83, // 1 to 9, 0, point
    86, 127, // the key next to left shift, menu
];

/// From `Key::CONTROL_LEFT` on.
const MODIFIERS: [u8; 8] = [29, 42, 56, 125, 97, 54, 100, 126];

pub fn code(key: Key) -> Option<u32> {
    let at = |first: Key| usize::from(key.0.checked_sub(first.0).unwrap_or(u16::MAX));
    ROW.get(at(Key::A))
        .or_else(|| MODIFIERS.get(at(Key::CONTROL_LEFT)))
        .map(|code| u32::from(*code))
}

/// The nearest key that Linux keyboards have. What it does is up to the
/// person's own bindings.
pub fn system(key: SystemKey) -> Option<u32> {
    match key {
        SystemKey::Back => Some(158),
        SystemKey::Power => Some(116),
        SystemKey::Wake => Some(143),
        SystemKey::Lock => Some(152),
        SystemKey::VolumeUp => Some(115),
        SystemKey::VolumeDown => Some(114),
        SystemKey::Mute => Some(113),
        SystemKey::Home
        | SystemKey::Recents
        | SystemKey::Notifications
        | SystemKey::QuickSettings
        | SystemKey::SecureAttention => None,
    }
}

#[cfg(test)]
#[path = "keycodes_tests.rs"]
mod tests;
