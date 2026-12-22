use super::*;

fn units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks::<2>();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}

#[test]
fn text_in_any_script_comes_back() {
    for text in [
        "hello",
        "السلام عليكم",
        "漢字 🎉👨‍👩‍👧",
        "one\ntwo\n\n",
        "tab\there",
    ] {
        assert_eq!(unpack(&pack(text)).as_deref(), Some(text));
    }
}

#[test]
fn each_line_gets_one_return_on_windows() {
    let expect: Vec<u16> = "a\r\nb\r\nc\0".encode_utf16().collect();
    assert_eq!(units(&pack("a\nb\r\nc")), expect);
}

#[test]
fn the_text_ends_at_the_first_zero() {
    let bytes: Vec<u8> = "ab\0cd".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(unpack(&bytes).as_deref(), Some("ab"));
    assert_eq!(unpack(&bytes[..3]).as_deref(), Some("a"));
    assert_eq!(unpack(&[]), None);
    assert_eq!(unpack(&[0, 0, 65, 0]), None);
}

#[test]
fn half_a_character_does_not_spoil_the_rest() {
    let bytes = [0x3D, 0xD8, b'x', 0];
    assert_eq!(unpack(&bytes).as_deref(), Some("\u{FFFD}x"));
}
