use super::*;

#[test]
fn names_are_one_short_line() {
    assert_eq!(clean_name("  desk\n\tpc "), "desk  pc");
    assert_eq!(clean_name("a\u{202E}b\u{0}c"), "abc");
    assert_eq!(clean_name("\u{7}  "), "unnamed device");
    assert_eq!(clean_name("\u{200B}\u{3164}"), "unnamed device");
    assert_eq!(clean_name("می\u{200C}خواهم"), "می\u{200C}خواهم");
    assert_eq!(clean_name(&"ن".repeat(500)).chars().count(), MAX_NAME);
}
