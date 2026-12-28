use super::*;

#[test]
fn a_program_can_switch_the_privilege_on() {
    may_shut_down().unwrap();
}

/// Whoever sees this run is signed in.
#[test]
fn a_pc_in_use_is_not_locked() {
    assert_ne!(is_locked(), Some(true));
}
