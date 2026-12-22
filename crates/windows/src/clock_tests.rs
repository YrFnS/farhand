use super::*;

fn off(at: Instant, elapsed: Duration) -> Duration {
    at.elapsed().abs_diff(elapsed)
}

/// Allows for a busy machine, but not for a wrong unit.
const NEAR: Duration = Duration::from_millis(100);

#[test]
fn both_kinds_of_time_become_the_same_instant() {
    let (ticks, per_second) = now();
    let back = per_second * 3;
    let three = Duration::from_secs(3);
    assert!(off(at_ticks(ticks - back), three) < NEAR);
    let units = i128::from(ticks - back) * 10_000_000 / i128::from(per_second);
    assert!(off(at_hundred_nanos(units as u64), three) < NEAR);
}

#[test]
fn a_time_that_makes_no_sense_is_now() {
    assert!(off(at_ticks(i64::MAX), Duration::ZERO) < NEAR);
    assert!(off(at_hundred_nanos(u64::MAX), Duration::ZERO) < NEAR);
}
