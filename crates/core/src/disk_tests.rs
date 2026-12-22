use super::*;

#[test]
fn replaces_whole_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.json");
    assert_eq!(read(&path).unwrap(), None);
    replace(&path, b"one, which is longer").unwrap();
    replace(&path, b"two").unwrap();
    assert_eq!(read(&path).unwrap().unwrap(), b"two");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("data");
    private_dir(&dir).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);

    // Also when a crash left an open file behind.
    let path = dir.join("key");
    fs::write(dir.join("key.new"), b"left").unwrap();
    fs::set_permissions(dir.join("key.new"), PermissionsExt::from_mode(0o644)).unwrap();
    replace(&path, b"secret").unwrap();
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn damaged_files_are_kept_side_by_side() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.json");
    for text in [b"1", b"2"] {
        fs::write(&path, text).unwrap();
        let aside = set_aside(&path).unwrap();
        assert_eq!(fs::read(aside).unwrap(), text);
    }
    assert!(!path.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}
