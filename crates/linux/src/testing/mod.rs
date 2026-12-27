//! A private Sway and a window in it, for tests on something real.

mod desk;
mod hyprland;
mod pipewire;
mod sway;
mod window;

pub use desk::{Desk, buttons, desk, desk_opened, near, typed, types};
pub use hyprland::{FakeHyprland, LOCK_SCREEN, Version};
pub use pipewire::Speakers;
pub use sway::Sway;
pub use window::{Seen, Window};

use std::time::{Duration, Instant};

/// More than any test copies.
pub const LARGEST_COPY: usize = 256 << 20;

/// Skips the rest of a test where a program isn't installed, and says so past
/// the test runner, which keeps the words of a test that passes to itself.
/// `scripts/e2e.sh` wants all of them, and there it fails.
#[cfg(test)]
macro_rules! need {
    ($($program:literal),+) => {
        $(if !$crate::testing::has($program) {
            return $crate::testing::skipped($program);
        })+
    };
}
#[cfg(test)]
pub(crate) use need;

#[cfg(test)]
pub(crate) fn skipped(program: &str) {
    use std::io::Write;

    let wanted = std::env::var_os("FARHAND_E2E").is_some();
    assert!(!wanted, "{program} isn't installed");
    let test = std::thread::current();
    let test = test.name().unwrap_or("a test").to_owned();
    _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}: {program} isn't installed"
    );
}

pub fn has(program: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|folder| folder.join(program).is_file())
}

/// Tries until it works, for things other programs do in their own time.
pub fn eventually<T>(what: &str, mut attempt: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(done) = attempt() {
            return done;
        }
        assert!(Instant::now() < end, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
