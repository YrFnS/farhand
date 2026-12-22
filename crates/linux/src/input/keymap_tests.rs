use xkbcommon::xkb::{MOD_NAME_ISO_LEVEL3_SHIFT, MOD_NAME_SHIFT};

use super::*;

fn keyboard(layout: &str, active: &str) -> MainKeyboard {
    MainKeyboard {
        layout: layout.into(),
        active: active.into(),
        ..MainKeyboard::default()
    }
}

fn layout(layout: &str, active: &str) -> Layout {
    Layout::of_desktop(None, Some(&keyboard(layout, active))).unwrap()
}

#[test]
fn letters_are_found_the_easiest_way() {
    let us = layout("us", "");
    let shift = 1 << us.keymap.mod_get_index(MOD_NAME_SHIFT);
    let press = |key, modifiers| {
        Some(Press {
            key,
            modifiers,
            group: 0,
        })
    };
    assert_eq!(us.press('a'), press(30, 0));
    assert_eq!(us.press('A'), press(30, shift));
    // Not the number block's.
    assert_eq!(us.press('1'), press(2, 0));
    assert_eq!(us.press('!'), press(2, shift));
    assert_eq!(us.press(' '), press(SPACE, 0));
    assert_eq!(us.press('\n'), press(ENTER, 0));
    assert_eq!(us.press('ا'), None);
}

#[test]
fn the_language_in_use_comes_first_and_the_others_after_it() {
    let both = layout("us,ara", "Arabic");
    assert_eq!(both.group, 1);
    assert_eq!(both.press('ا').unwrap().group, 1);
    assert_eq!(both.press('a').unwrap().group, 0);
    assert_eq!(both.press(' ').unwrap().group, 1);
    assert_eq!(layout("us,ara", "English (US)").group, 0);
}

#[test]
fn a_third_level_uses_the_layouts_own_modifier() {
    let german = layout("de", "");
    let at = german.press('@').unwrap();
    assert_eq!(at.key, 16);
    let level3 = german.keymap.mod_get_index(MOD_NAME_ISO_LEVEL3_SHIFT);
    assert_eq!(at.modifiers, 1 << level3);
}

#[test]
fn a_made_up_layout_types_what_it_was_made_for() {
    let letters = "سلام 😀é\n\tس";
    let made = MadeUp::new(letters.chars(), |key| key == 2).unwrap();
    let context = Context::new(CONTEXT_NO_FLAGS);
    let keymap = Keymap::new_from_string(
        &context,
        made.text.clone(),
        KEYMAP_FORMAT_TEXT_V1,
        COMPILE_NO_FLAGS,
    )
    .unwrap();
    for letter in letters.chars() {
        let key = made.key(letter).unwrap();
        assert_ne!(key, 2, "that key is held");
        let symbols = keymap.key_get_syms_by_level(Keycode::new(key + OFFSET), 0, 0);
        let typed = char::from_u32(keysym_to_utf32(symbols[0])).unwrap();
        // Enter types a carriage return, as on any keyboard.
        assert_eq!(typed, if letter == '\n' { '\r' } else { letter });
    }
}

#[test]
fn a_made_up_layout_is_never_taken_for_the_persons_own() {
    let made = MadeUp::new("س".chars(), |_| false).unwrap();
    let known = keyboard("de", "");
    let found = Layout::of_desktop(Some(made.text), Some(&known)).unwrap();
    assert!(found.press('ß').is_some());
}

#[test]
fn what_the_desktop_sent_counts_more_than_the_names() {
    let german = layout("de", "").text;
    let found = Layout::of_desktop(Some(german), Some(&keyboard("us", ""))).unwrap();
    assert!(found.press('ß').is_some());
}

#[test]
fn more_letters_than_keys_leave_the_last_ones_out() {
    let many: Vec<char> = ('一'..).take(60).collect();
    let made = MadeUp::new(many.iter().copied(), |_| false).unwrap();
    assert!(made.key(many[0]).is_some());
    assert!(made.key(many[40]).is_some());
    assert!(made.key(many[59]).is_none());
}
