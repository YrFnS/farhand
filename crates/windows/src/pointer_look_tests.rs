use super::*;

fn windows_own(name: PCWSTR) -> HCURSOR {
    // SAFETY: the name is one of Windows' own.
    unsafe { LoadCursorW(None, name) }.unwrap()
}

#[test]
fn each_of_windows_own_has_its_name() {
    for (name, want) in NAMED {
        assert_eq!(look(CURSOR_SHOWING, windows_own(name)), want);
    }
}

#[test]
fn a_programs_own_picture_counts_as_an_arrow() {
    let own = HCURSOR(std::ptr::without_provenance_mut(0x7777_0000));
    assert_eq!(look(CURSOR_SHOWING, own), PointerLook::Arrow);
}

#[test]
fn only_a_program_hides_it() {
    let arrow = windows_own(IDC_ARROW);
    assert_eq!(look(CURSORINFO_FLAGS(0), arrow), PointerLook::Hidden);
    assert_eq!(
        look(CURSOR_SHOWING, HCURSOR::default()),
        PointerLook::Hidden
    );
    let text = windows_own(IDC_IBEAM);
    assert_eq!(look(CURSOR_SUPPRESSED, text), PointerLook::Text);
}
