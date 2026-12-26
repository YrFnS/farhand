use super::*;

#[test]
fn paths_survive_being_addresses() {
    let odd = OsString::from_vec(b"/tmp/\xFF bad".to_vec());
    let files: Vec<PathBuf> = vec!["/home/me/صورة 1%.jpg".into(), "/a#b?c".into(), odd.into()];
    let list = write(&files);
    assert!(list.iter().all(|uri| uri.is_ascii() && !uri.contains(' ')));
    assert_eq!(read(&list.join("\r\n")), Some(files));
}

#[test]
fn only_files_of_this_pc_count() {
    let one = |path: &str| Some(vec![PathBuf::from(path)]);
    assert_eq!(read("# a note\r\nfile:///a%20b\r\n"), one("/a b"));
    assert_eq!(read("file://localhost/a\n"), one("/a"));
    for other in [
        "https://example.com/a",
        "file:///a\nhttps://example.com/a",
        "file://elsewhere/a",
        "file:///a%2",
        "file:///a%zz",
        "file:///a%00b",
        "",
    ] {
        assert_eq!(read(other), None, "{other}");
    }
}
