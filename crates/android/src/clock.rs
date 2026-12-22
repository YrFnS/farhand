//! `System.nanoTime()` as an `Instant`. On Android both read the same clock,
//! but neither says so, so the distance between them is measured once.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use jni::Env;

use crate::error::Result;
use crate::java::JSystem;

#[derive(Debug, Clone, Copy)]
pub struct Clock {
    instant: Instant,
    nanos: i64,
}

static CLOCK: OnceLock<Clock> = OnceLock::new();

/// Tries this often and keeps the reading that took least time, because a
/// thread switch in the middle would shift every time after it.
const TRIES: usize = 16;

impl Clock {
    pub fn of_the_app(env: &mut Env<'_>) -> Result<Self> {
        if let Some(clock) = CLOCK.get() {
            return Ok(*clock);
        }
        let clock = Self::measure(|| Ok(JSystem::nano_time(env)?))?;
        Ok(*CLOCK.get_or_init(|| clock))
    }

    pub fn measure(mut nano_time: impl FnMut() -> Result<i64>) -> Result<Self> {
        let mut best: Option<(Duration, Self)> = None;
        for _ in 0..TRIES {
            let before = Instant::now();
            let nanos = nano_time()?;
            let took = before.elapsed();
            if best.is_none_or(|(least, _)| took < least) {
                let instant = before + took / 2;
                best = Some((took, Self { instant, nanos }));
            }
        }
        let clock = best.map(|(_, clock)| clock);
        Ok(clock.expect("it is measured at least once"))
    }

    /// A time from Kotlin. One that lies ahead, or before the clock began, is
    /// a mistake there and becomes now.
    pub fn instant(&self, nanos: i64) -> Instant {
        let now = Instant::now();
        let away = i128::from(nanos) - i128::from(self.nanos);
        let distance = Duration::from_nanos(u64::try_from(away.unsigned_abs()).unwrap_or(u64::MAX));
        let instant = if away >= 0 {
            self.instant.checked_add(distance)
        } else {
            self.instant.checked_sub(distance)
        };
        instant.map_or(now, |instant| instant.min(now))
    }
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
