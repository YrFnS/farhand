use super::*;

#[test]
fn a_farhand_that_ends_at_once_does_not_start_again_for_ever() {
    assert!(!comes_back(Duration::from_secs(5), true));
    assert!(comes_back(Duration::from_secs(61), true));
    assert!(!comes_back(Duration::from_secs(61), false));
    assert!(guarded(|| panic!("a mistake"), || ()).is_err());
}
