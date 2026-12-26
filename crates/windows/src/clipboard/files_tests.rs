use super::*;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn paths_go_there_and_back() {
    let paths = vec![wide(r"C:\صورة 1.jpg"), wide(r"\\pc\share\a"), vec![0xD800]];
    let bytes = pack(paths.clone());
    assert_eq!(
        bytes[..20],
        [20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]
    );
    assert_eq!(bytes[bytes.len() - 4..], [0; 4]);
    assert_eq!(unpack(&bytes), Some(paths));
}

#[test]
fn rubbish_is_no_list() {
    let good = pack([wide("a")]);
    for end in 0..HEADER + 2 {
        assert_eq!(unpack(&good[..end]), None, "{end}");
    }
    let mut narrow = good.clone();
    narrow[WIDE] = 0;
    assert_eq!(unpack(&narrow), None);
    let mut far = good;
    far[3] = 0xFF;
    assert_eq!(unpack(&far), None);
    assert_eq!(unpack(&pack([])), None);
}
