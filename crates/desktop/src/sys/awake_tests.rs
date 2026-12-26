use super::*;

#[test]
fn windows_is_told_what_is_needed_and_when_nothing_is() {
    assert_eq!(Awake::when(false, false), Awake::No);
    assert_eq!(Awake::when(false, true), Awake::Pc);
    assert_eq!(Awake::when(true, false), Awake::Screen);
    Awake::Screen.wish();
    assert!(Awake::Pc.wish().contains(ES_DISPLAY_REQUIRED));
    let before = Awake::No.wish();
    assert!(before.contains(ES_SYSTEM_REQUIRED) && !before.contains(ES_DISPLAY_REQUIRED));
    assert_eq!(Awake::No.wish(), ES_CONTINUOUS);
}
