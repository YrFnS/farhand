use super::*;

#[test]
fn every_named_key_has_exactly_one_place() {
    for (name, key) in Key::NAMED {
        let codes = TABLE.iter().filter(|(_, known)| known == key).count();
        assert_eq!(codes, 1, "{name}");
    }
    assert_eq!(TABLE.len(), Key::NAMED.len());
    for (code, key) in TABLE {
        assert_eq!(from_code(*code), Some(*key));
    }
    assert_eq!(from_code(KeyCode::LaunchMail), None);
}

#[test]
fn us_letters_follow_the_keyboard() {
    assert_eq!(us_letter(Key::A, false), Some('a'));
    assert_eq!(us_letter(Key::Z, true), Some('Z'));
    assert_eq!(us_letter(Key::DIGIT_1, true), Some('!'));
    assert_eq!(us_letter(Key::DIGIT_0, false), Some('0'));
    assert_eq!(us_letter(Key::ENTER, false), None);
    assert_eq!(us_letter(Key::SLASH, true), Some('?'));
    assert_eq!(us_letter(Key(1), false), None);
}
