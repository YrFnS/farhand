use super::*;

#[test]
fn the_key_is_made_once() {
    let dir = tempfile::tempdir().unwrap();
    let first = load(dir.path()).unwrap();
    let again = load(dir.path()).unwrap();
    assert_eq!(first.to_bytes(), again.to_bytes());

    let other = tempfile::tempdir().unwrap();
    assert_ne!(load(other.path()).unwrap().to_bytes(), first.to_bytes());
}

#[test]
fn a_damaged_key_is_an_error_and_stays() {
    let dir = tempfile::tempdir().unwrap();
    load(dir.path()).unwrap();
    let path = dir.path().join(FILE);
    let good = std::fs::read(&path).unwrap();
    let mut flipped = good.clone();
    flipped[3] = if flipped[3] == b'0' { b'1' } else { b'0' };
    for bad in [&flipped[..], &good[..40], b""] {
        std::fs::write(&path, bad).unwrap();
        let error = load(dir.path()).unwrap_err();
        assert!(matches!(error, Error::Storage { .. }), "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), bad);
    }
}
