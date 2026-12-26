use super::*;

#[test]
fn stop_keys_are_read_as_people_write_them() {
    assert_eq!(
        parse("Ctrl+Alt+Shift+Escape"),
        Ok((CONTROL | ALT | SHIFT, 0x1B))
    );
    assert_eq!(parse("win + f12"), Ok((WIN, 0x7B)));
    assert_eq!(parse("ctrl+q"), Ok((CONTROL, 0x51)));
    for wrong in [
        "",
        "Escape",
        "Shift+A",
        "Ctrl",
        "Ctrl+A+B",
        "Ctrl+Nope",
        "Ctrl+F25",
    ] {
        assert!(parse(wrong).is_err(), "{wrong}");
    }
    let usual = crate::prefs::Prefs::default().stop_key;
    assert!(parse(&usual).is_ok());
}

#[test]
fn the_stop_key_is_told_from_a_system_key() {
    let stop = parse("Ctrl+Alt+Shift+Escape").unwrap();
    assert!(is_stop(stop, 0x1B, CONTROL | ALT | SHIFT));
    // Without all of them it is the system's, and goes to the viewer.
    assert!(!is_stop(stop, 0x1B, CONTROL | SHIFT));
    assert!(!is_stop(stop, 0x09, CONTROL | ALT | SHIFT));
}

#[test]
fn only_the_systems_own_keys_are_taken() {
    assert_eq!(system_key(0x5B, false, false), Some(Key::META_LEFT));
    assert_eq!(system_key(0x09, true, false), Some(Key::TAB));
    assert_eq!(system_key(0x09, false, false), None);
    assert_eq!(system_key(0x1B, false, true), Some(Key::ESCAPE));
    assert_eq!(system_key(0x41, true, true), None);
}
