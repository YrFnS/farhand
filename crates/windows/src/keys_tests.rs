use std::collections::HashMap;

use super::*;

#[test]
fn every_named_key_has_a_stroke_of_its_own() {
    let mut seen = HashMap::new();
    for (name, key) in Key::NAMED {
        let stroke = stroke(*key).unwrap_or_else(|| panic!("{name} has no stroke"));
        assert!((1..=0x7F).contains(&stroke.scan), "{name}");
        let twin = seen.insert((stroke.scan, stroke.extended), name);
        assert_eq!(twin, None, "{name}");
    }
}

/// The grey keys share their numbers with the number pad. Only the flag
/// tells them apart.
#[test]
fn the_grey_keys_are_extended_and_their_twins_are_not() {
    let twins = [
        (Key::HOME, Key::NUMPAD_7),
        (Key::ARROW_UP, Key::NUMPAD_8),
        (Key::PAGE_UP, Key::NUMPAD_9),
        (Key::ARROW_LEFT, Key::NUMPAD_4),
        (Key::ARROW_RIGHT, Key::NUMPAD_6),
        (Key::END, Key::NUMPAD_1),
        (Key::ARROW_DOWN, Key::NUMPAD_2),
        (Key::PAGE_DOWN, Key::NUMPAD_3),
        (Key::INSERT, Key::NUMPAD_0),
        (Key::DELETE, Key::NUMPAD_DECIMAL),
        (Key::NUMPAD_ENTER, Key::ENTER),
        (Key::NUMPAD_DIVIDE, Key::SLASH),
        (Key::PRINT_SCREEN, Key::NUMPAD_MULTIPLY),
        (Key::CONTROL_RIGHT, Key::CONTROL_LEFT),
        (Key::ALT_RIGHT, Key::ALT_LEFT),
        (Key::NUM_LOCK, Key::PAUSE),
    ];
    for (grey, twin) in twins {
        let (grey, twin) = (stroke(grey).unwrap(), stroke(twin).unwrap());
        assert_eq!(grey.scan, twin.scan);
        assert!(grey.extended && !twin.extended);
    }
}

#[test]
fn the_rows_that_are_counted_start_and_end_right() {
    let scan = |key| stroke(key).unwrap().scan;
    assert_eq!([scan(Key::DIGIT_1), scan(Key::DIGIT_9)], [0x02, 0x0A]);
    assert_eq!(scan(Key::DIGIT_0), 0x0B);
    assert_eq!([scan(Key::F1), scan(Key::F10)], [0x3B, 0x44]);
}

#[test]
fn a_key_without_a_name_has_no_stroke() {
    assert_eq!(stroke(Key(0)), None);
    assert_eq!(stroke(Key(0xFFFF)), None);
}
