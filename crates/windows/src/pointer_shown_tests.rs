use super::*;

#[test]
#[ignore = "on a real Windows: Wine has no Mouse Keys"]
fn mouse_keys_are_on_while_needed_and_then_as_before() {
    let before = read().unwrap();
    let first = PointerShown::with_mouse_keys().unwrap();
    let second = PointerShown::with_mouse_keys().unwrap();
    assert_ne!(read().unwrap().dwFlags & MKF_MOUSEKEYSON, 0);
    drop(first);
    assert_ne!(read().unwrap().dwFlags & MKF_MOUSEKEYSON, 0);
    drop(second);
    assert_eq!(read().unwrap(), before);
}
