//! winit's names for places on a keyboard, and the wire's.

use farhand_proto::Key;
use winit::keyboard::KeyCode;

#[rustfmt::skip]
const TABLE: &[(KeyCode, Key)] = &[
    (KeyCode::KeyA, Key::A),
    (KeyCode::KeyB, Key::B),
    (KeyCode::KeyC, Key::C),
    (KeyCode::KeyD, Key::D),
    (KeyCode::KeyE, Key::E),
    (KeyCode::KeyF, Key::F),
    (KeyCode::KeyG, Key::G),
    (KeyCode::KeyH, Key::H),
    (KeyCode::KeyI, Key::I),
    (KeyCode::KeyJ, Key::J),
    (KeyCode::KeyK, Key::K),
    (KeyCode::KeyL, Key::L),
    (KeyCode::KeyM, Key::M),
    (KeyCode::KeyN, Key::N),
    (KeyCode::KeyO, Key::O),
    (KeyCode::KeyP, Key::P),
    (KeyCode::KeyQ, Key::Q),
    (KeyCode::KeyR, Key::R),
    (KeyCode::KeyS, Key::S),
    (KeyCode::KeyT, Key::T),
    (KeyCode::KeyU, Key::U),
    (KeyCode::KeyV, Key::V),
    (KeyCode::KeyW, Key::W),
    (KeyCode::KeyX, Key::X),
    (KeyCode::KeyY, Key::Y),
    (KeyCode::KeyZ, Key::Z),
    (KeyCode::Digit1, Key::DIGIT_1),
    (KeyCode::Digit2, Key::DIGIT_2),
    (KeyCode::Digit3, Key::DIGIT_3),
    (KeyCode::Digit4, Key::DIGIT_4),
    (KeyCode::Digit5, Key::DIGIT_5),
    (KeyCode::Digit6, Key::DIGIT_6),
    (KeyCode::Digit7, Key::DIGIT_7),
    (KeyCode::Digit8, Key::DIGIT_8),
    (KeyCode::Digit9, Key::DIGIT_9),
    (KeyCode::Digit0, Key::DIGIT_0),
    (KeyCode::Enter, Key::ENTER),
    (KeyCode::Escape, Key::ESCAPE),
    (KeyCode::Backspace, Key::BACKSPACE),
    (KeyCode::Tab, Key::TAB),
    (KeyCode::Space, Key::SPACE),
    (KeyCode::Minus, Key::MINUS),
    (KeyCode::Equal, Key::EQUAL),
    (KeyCode::BracketLeft, Key::BRACKET_LEFT),
    (KeyCode::BracketRight, Key::BRACKET_RIGHT),
    (KeyCode::Backslash, Key::BACKSLASH),
    (KeyCode::Semicolon, Key::SEMICOLON),
    (KeyCode::Quote, Key::QUOTE),
    (KeyCode::Backquote, Key::BACKQUOTE),
    (KeyCode::Comma, Key::COMMA),
    (KeyCode::Period, Key::PERIOD),
    (KeyCode::Slash, Key::SLASH),
    (KeyCode::CapsLock, Key::CAPS_LOCK),
    (KeyCode::F1, Key::F1),
    (KeyCode::F2, Key::F2),
    (KeyCode::F3, Key::F3),
    (KeyCode::F4, Key::F4),
    (KeyCode::F5, Key::F5),
    (KeyCode::F6, Key::F6),
    (KeyCode::F7, Key::F7),
    (KeyCode::F8, Key::F8),
    (KeyCode::F9, Key::F9),
    (KeyCode::F10, Key::F10),
    (KeyCode::F11, Key::F11),
    (KeyCode::F12, Key::F12),
    (KeyCode::PrintScreen, Key::PRINT_SCREEN),
    (KeyCode::ScrollLock, Key::SCROLL_LOCK),
    (KeyCode::Pause, Key::PAUSE),
    (KeyCode::Insert, Key::INSERT),
    (KeyCode::Home, Key::HOME),
    (KeyCode::PageUp, Key::PAGE_UP),
    (KeyCode::Delete, Key::DELETE),
    (KeyCode::End, Key::END),
    (KeyCode::PageDown, Key::PAGE_DOWN),
    (KeyCode::ArrowRight, Key::ARROW_RIGHT),
    (KeyCode::ArrowLeft, Key::ARROW_LEFT),
    (KeyCode::ArrowDown, Key::ARROW_DOWN),
    (KeyCode::ArrowUp, Key::ARROW_UP),
    (KeyCode::NumLock, Key::NUM_LOCK),
    (KeyCode::NumpadDivide, Key::NUMPAD_DIVIDE),
    (KeyCode::NumpadMultiply, Key::NUMPAD_MULTIPLY),
    (KeyCode::NumpadSubtract, Key::NUMPAD_SUBTRACT),
    (KeyCode::NumpadAdd, Key::NUMPAD_ADD),
    (KeyCode::NumpadEnter, Key::NUMPAD_ENTER),
    (KeyCode::Numpad1, Key::NUMPAD_1),
    (KeyCode::Numpad2, Key::NUMPAD_2),
    (KeyCode::Numpad3, Key::NUMPAD_3),
    (KeyCode::Numpad4, Key::NUMPAD_4),
    (KeyCode::Numpad5, Key::NUMPAD_5),
    (KeyCode::Numpad6, Key::NUMPAD_6),
    (KeyCode::Numpad7, Key::NUMPAD_7),
    (KeyCode::Numpad8, Key::NUMPAD_8),
    (KeyCode::Numpad9, Key::NUMPAD_9),
    (KeyCode::Numpad0, Key::NUMPAD_0),
    (KeyCode::NumpadDecimal, Key::NUMPAD_DECIMAL),
    (KeyCode::IntlBackslash, Key::INTL_BACKSLASH),
    (KeyCode::ContextMenu, Key::CONTEXT_MENU),
    (KeyCode::ControlLeft, Key::CONTROL_LEFT),
    (KeyCode::ShiftLeft, Key::SHIFT_LEFT),
    (KeyCode::AltLeft, Key::ALT_LEFT),
    (KeyCode::SuperLeft, Key::META_LEFT),
    (KeyCode::ControlRight, Key::CONTROL_RIGHT),
    (KeyCode::ShiftRight, Key::SHIFT_RIGHT),
    (KeyCode::AltRight, Key::ALT_RIGHT),
    (KeyCode::SuperRight, Key::META_RIGHT),
];

/// The same place on the host's keyboard. The host's own layout decides what
/// it types.
pub fn from_code(code: KeyCode) -> Option<Key> {
    TABLE
        .iter()
        .find_map(|(known, key)| (*known == code).then_some(*key))
}

/// What a US keyboard types there, to notice when this PC's layout or an
/// input method made something else of the key.
pub fn us_letter(key: Key, shift: bool) -> Option<char> {
    const PLAIN: &[u8] = b"abcdefghijklmnopqrstuvwxyz1234567890";
    const SHIFTED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()";
    const MARKS: &[(Key, char, char)] = &[
        (Key::SPACE, ' ', ' '),
        (Key::MINUS, '-', '_'),
        (Key::EQUAL, '=', '+'),
        (Key::BRACKET_LEFT, '[', '{'),
        (Key::BRACKET_RIGHT, ']', '}'),
        (Key::BACKSLASH, '\\', '|'),
        (Key::SEMICOLON, ';', ':'),
        (Key::QUOTE, '\'', '"'),
        (Key::BACKQUOTE, '`', '~'),
        (Key::COMMA, ',', '<'),
        (Key::PERIOD, '.', '>'),
        (Key::SLASH, '/', '?'),
    ];
    let letters = if shift { SHIFTED } else { PLAIN };
    let place = key.0.checked_sub(Key::A.0).map(usize::from);
    if let Some(letter) = place.and_then(|place| letters.get(place)) {
        return Some(char::from(*letter));
    }
    MARKS
        .iter()
        .find(|(known, _, _)| *known == key)
        .map(|(_, plain, shifted)| if shift { *shifted } else { *plain })
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
