use super::*;

#[test]
fn this_process_has_a_level_that_exists() {
    // SAFETY: takes nothing.
    let token = token(unsafe { GetCurrentProcess() }).unwrap();
    // From low, over ordinary and administrator, to the system's own.
    let level = level(&token).unwrap();
    assert!((0x1000..=0x4000).contains(&level), "{level:#x}");
    assert!(!on_a_secure_desktop());
}

#[test]
fn a_complaint_comes_once_in_a_while() {
    let mut blocked = Blocked::new();
    assert_eq!(blocked.seldom(Ok(())), Ok(()));
    assert_eq!(blocked.seldom(Err(refused())), Err(refused()));
    assert_eq!(blocked.seldom(Err(refused())), Ok(()));
    blocked.told = Instant::now().checked_sub(REPEAT);
    assert!(blocked.seldom(Err(refused())).is_err());
}
