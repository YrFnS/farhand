use super::*;

/// The wishes of this thread. Asking leaves them as they are.
fn wishes() -> u32 {
    // SAFETY: takes flags. Without the lasting one nothing is changed.
    unsafe { SetThreadExecutionState(ES_SYSTEM_REQUIRED) }.0
}

#[test]
#[ignore = "alone: Wine keeps one wish for the whole program, and other tests have theirs"]
fn the_screen_stays_on_until_the_last_look_and_no_longer() {
    let asked = ES_DISPLAY_REQUIRED.0 | ES_SYSTEM_REQUIRED.0;
    // SAFETY: takes a flag. Wine begins with some wishes of its own.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    assert_eq!(wishes() & ES_DISPLAY_REQUIRED.0, 0);
    let awake = Awake::new();
    assert!(awake.exact);
    assert_eq!(wishes() & asked, asked);
    drop(awake);
    assert_eq!(wishes() & ES_DISPLAY_REQUIRED.0, 0);
}
