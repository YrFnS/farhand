use std::collections::BTreeMap;

use super::*;

#[test]
fn every_named_key_has_a_code_of_its_own() {
    let mut taken = BTreeMap::new();
    for (name, key) in Key::NAMED {
        let code = code(*key).unwrap_or_else(|| panic!("{name} has no code"));
        assert!(code > 0 && code < 248, "{name}");
        assert_eq!(taken.insert(code, name), None, "{name} shares a code");
    }
}

#[test]
fn some_codes_are_what_linux_says() {
    for (key, linux) in [
        (Key::A, 30),
        (Key::Z, 44),
        (Key::DIGIT_1, 2),
        (Key::DIGIT_0, 11),
        (Key::ENTER, ENTER),
        (Key::TAB, TAB),
        (Key::SPACE, SPACE),
        (Key::BACKSLASH, 43),
        (Key::SEMICOLON, 39),
        (Key::BACKQUOTE, 41),
        (Key::F1, 59),
        (Key::F11, 87),
        (Key::F12, 88),
        (Key::PRINT_SCREEN, 99),
        (Key::PAUSE, 119),
        (Key::DELETE, 111),
        (Key::ARROW_UP, 103),
        (Key::NUMPAD_ENTER, 96),
        (Key::NUMPAD_7, 71),
        (Key::NUMPAD_0, 82),
        (Key::NUMPAD_DECIMAL, 83),
        (Key::INTL_BACKSLASH, 86),
        (Key::CONTEXT_MENU, 127),
        (Key::CONTROL_LEFT, 29),
        (Key::META_RIGHT, 126),
    ] {
        assert_eq!(code(key), Some(linux), "{key:?}");
    }
}

#[test]
fn unknown_numbers_have_no_code() {
    for usage in [0, 3, 0x66, 0xDF, 0xE8, u16::MAX] {
        assert_eq!(code(Key(usage)), None, "{usage:#x}");
    }
}
