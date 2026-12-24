//! Brings farhand back after a crash, where it starts at login: then the PC
//! is one that is reached from elsewhere. Linux has its systemd unit for it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::System::Recovery::{
    RESTART_NO_PATCH, RESTART_NO_REBOOT, RegisterApplicationRestart, UnregisterApplicationRestart,
};
use windows::core::w;

use super::autostart;

/// One that ends sooner would only end again. Windows' own rule is the same.
const LONG_ENOUGH: Duration = Duration::from_secs(60);

/// For a crash inside a driver or another part that isn't Rust. Windows
/// starts farhand again after its own report.
pub fn after_a_fault(on: bool) {
    // SAFETY: the text is a constant that ends properly.
    unsafe {
        // Without it farhand runs all the same.
        _ = if on {
            RegisterApplicationRestart(w!("--background"), RESTART_NO_PATCH | RESTART_NO_REBOOT)
        } else {
            UnregisterApplicationRestart()
        };
    }
}

/// Runs the app. When that fails after a while, `let_go` leaves its place to
/// a new farhand, which is started here.
pub fn guarded(
    run: impl FnOnce() -> Result<(), String>,
    let_go: impl FnOnce(),
) -> Result<(), String> {
    let start = Instant::now();
    // What it leaves behind is dropped by `let_go` and looked at by nobody.
    let ended = catch_unwind(AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("farhand ran into a mistake of its own.".into()));
    if ended.is_err() && comes_back(start.elapsed(), autostart::is_on()) {
        _ = catch_unwind(AssertUnwindSafe(let_go));
        let program = std::env::current_exe();
        _ = program.and_then(|program| Command::new(program).arg("--background").spawn());
    }
    ended
}

fn comes_back(ran: Duration, starts_at_login: bool) -> bool {
    starts_at_login && ran >= LONG_ENOUGH
}

#[cfg(test)]
#[test]
fn a_farhand_that_ends_at_once_does_not_start_again_for_ever() {
    assert!(!comes_back(Duration::from_secs(5), true));
    assert!(comes_back(Duration::from_secs(61), true));
    assert!(!comes_back(Duration::from_secs(61), false));
    assert!(guarded(|| panic!("a mistake"), || ()).is_err());
}
