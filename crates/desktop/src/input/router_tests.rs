use super::*;

fn press(key: Key, down: bool) -> Press<'static> {
    Press {
        key,
        down,
        repeat: false,
        text: None,
    }
}

fn key(key: Key, down: bool) -> Outcome {
    Outcome::Send(vec![InputEvent::Key { key, down }])
}

#[test]
fn keys_go_down_and_up_once() {
    let mut router = Router::new(Platform::Linux);
    assert_eq!(router.press(press(Key::A, true)), key(Key::A, true));
    let again = Press {
        repeat: true,
        ..press(Key::A, true)
    };
    assert_eq!(router.press(again), Outcome::Nothing);
    assert_eq!(router.press(press(Key::A, false)), key(Key::A, false));
    assert_eq!(router.press(press(Key::A, false)), Outcome::Nothing);
}

#[test]
fn a_held_key_repeats_only_for_windows() {
    let mut router = Router::new(Platform::Windows);
    router.press(press(Key::A, true));
    let again = Press {
        repeat: true,
        ..press(Key::A, true)
    };
    assert_eq!(router.press(again), key(Key::A, true));
    // A repeat of a key that was pressed in another window is not ours.
    let other = Press {
        repeat: true,
        ..press(Key::B, true)
    };
    assert_eq!(router.press(other), Outcome::Nothing);
}

#[test]
fn our_chord_lets_go_there_and_stays_here() {
    let mut router = Router::new(Platform::Windows);
    for modifier in [Key::CONTROL_LEFT, Key::ALT_LEFT, Key::SHIFT_RIGHT] {
        assert_eq!(router.press(press(modifier, true)), key(modifier, true));
    }
    assert_eq!(
        router.press(press(Key::Z, true)),
        Outcome::Local(Local::Grab, vec![InputEvent::ReleaseAll])
    );
    for up in [Key::Z, Key::CONTROL_LEFT, Key::ALT_LEFT, Key::SHIFT_RIGHT] {
        assert_eq!(router.press(press(up, false)), Outcome::Nothing);
    }
    assert_eq!(router.press(press(Key::Z, true)), key(Key::Z, true));
}

#[test]
fn f11_alone_is_ours_and_with_a_modifier_theirs() {
    let mut router = Router::new(Platform::Linux);
    assert_eq!(
        router.press(press(Key::F11, true)),
        Outcome::Local(Local::FullScreen, vec![])
    );
    assert_eq!(router.press(press(Key::F11, false)), Outcome::Nothing);
    router.press(press(Key::CONTROL_LEFT, true));
    assert_eq!(router.press(press(Key::F11, true)), key(Key::F11, true));
}

#[test]
fn losing_the_keyboard_lets_go_of_everything() {
    let mut router = Router::new(Platform::Linux);
    assert_eq!(router.release(), None);
    router.press(press(Key::META_LEFT, true));
    assert_eq!(router.release(), Some(InputEvent::ReleaseAll));
    assert_eq!(router.press(press(Key::META_LEFT, false)), Outcome::Nothing);
}

#[test]
fn a_phone_gets_other_layouts_as_text() {
    let mut router = Router::new(Platform::Android);
    let typed = |text| Press {
        text: Some(text),
        ..press(Key::H, true)
    };
    let arabic = Outcome::Send(vec![InputEvent::Text("ا".into())]);
    assert_eq!(router.press(typed("ا")), arabic);
    let held = Press {
        repeat: true,
        ..typed("ا")
    };
    assert_eq!(router.press(held), arabic);
    assert_eq!(router.press(press(Key::H, false)), Outcome::Nothing);
    // The letter a US keyboard has there stays a key, and so does a shortcut.
    assert_eq!(router.press(typed("h")), key(Key::H, true));
    router.press(press(Key::H, false));
    router.press(press(Key::CONTROL_LEFT, true));
    assert_eq!(router.press(typed("ا")), key(Key::H, true));
}

#[test]
fn a_pc_always_gets_places_not_letters() {
    let mut router = Router::new(Platform::Linux);
    let arabic = Press {
        text: Some("ا"),
        ..press(Key::H, true)
    };
    assert_eq!(router.press(arabic), key(Key::H, true));
}
