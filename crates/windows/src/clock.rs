//! Windows stamps pictures and sound with its performance counter, which is
//! what `Instant` reads too, but `Instant` won't say its number.

use std::time::{Duration, Instant};

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Ticks of the counter since the computer started.
fn now() -> (i64, i64) {
    let (mut ticks, mut per_second) = (0, 0);
    // SAFETY: both pointers are to live numbers, which the calls fill. They
    // can't fail on any Windows since XP.
    unsafe {
        _ = QueryPerformanceCounter(&raw mut ticks);
        _ = QueryPerformanceFrequency(&raw mut per_second);
    }
    (ticks, per_second.max(1))
}

fn ago(elapsed: Duration) -> Instant {
    let now = Instant::now();
    now.checked_sub(elapsed).unwrap_or(now)
}

/// When the counter stood at `ticks`. A time still ahead becomes now.
pub fn at_ticks(ticks: i64) -> Instant {
    let (now, per_second) = now();
    let elapsed = now.saturating_sub(ticks).max(0);
    ago(Duration::from_secs_f64(elapsed as f64 / per_second as f64))
}

/// The same for a time in units of 100 nanoseconds, as sound has it.
pub fn at_hundred_nanos(units: u64) -> Instant {
    let (now, per_second) = now();
    let now = i128::from(now) * 10_000_000 / i128::from(per_second);
    let elapsed = u64::try_from(now - i128::from(units)).unwrap_or(0);
    ago(Duration::from_nanos(elapsed.saturating_mul(100)))
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
