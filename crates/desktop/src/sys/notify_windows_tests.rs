use super::*;

#[test]
fn a_long_text_is_cut_between_letters() {
    let mut room = [0; 6];
    fill(&mut room, "ab\u{1F600}\u{1F600}");
    assert_eq!(String::from_utf16(&room[..4]).unwrap(), "ab\u{1F600}");
    assert_eq!(room[4..], [0, 0]);
}

#[test]
fn windows_takes_it() {
    let told = std::thread::spawn(|| tell("Phone", "a.zip arrived"));
    std::thread::sleep(Duration::from_secs(1));
    assert!(!told.is_finished(), "it isn't there any more");
}
