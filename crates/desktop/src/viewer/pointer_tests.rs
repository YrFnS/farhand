use super::*;

const PC: Case = Case {
    here: true,
    control: true,
    phone: false,
    locked: false,
    own: false,
};

#[test]
fn this_pc_draws_the_pointer_as_the_host_says() {
    assert!(PC.apart());
    assert_eq!(PC.shows(PointerLook::Text), Some(CursorIcon::Text));
    // A film hides it over there, so it is gone here.
    assert_eq!(PC.shows(PointerLook::Hidden), None);
}

#[test]
fn exactly_one_pointer_shows_over_a_pcs_picture() {
    for here in [true, false] {
        for locked in [true, false] {
            let case = Case { here, locked, ..PC };
            let shown = case.shows(PointerLook::Arrow).is_some();
            assert_ne!(shown, !case.apart(), "{case:?}");
        }
    }
}

#[test]
fn a_game_gets_its_pointer_in_the_picture() {
    let case = Case { locked: true, ..PC };
    assert!(!case.apart());
    assert_eq!(case.shows(PointerLook::Arrow), None);
}

#[test]
fn this_windows_own_buttons_always_get_an_arrow() {
    for case in [
        Case { own: true, ..PC },
        Case { phone: true, ..PC },
        Case {
            control: false,
            ..PC
        },
    ] {
        let shown = case.shows(PointerLook::Hidden);
        assert_eq!(shown, Some(CursorIcon::Default), "{case:?}");
    }
    // Who may only look sees the host's own movements in the picture.
    assert!(
        !Case {
            control: false,
            ..PC
        }
        .apart()
    );
}
