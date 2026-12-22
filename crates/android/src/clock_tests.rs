use std::time::Duration;

use super::*;

const MILLI: i64 = 1_000_000;

fn clock_at(nanos: i64) -> (Clock, Instant) {
    let start = Instant::now();
    let measured = Clock::measure(|| Ok(nanos + nanos_since(start))).unwrap();
    (measured, start)
}

fn nanos_since(start: Instant) -> i64 {
    i64::try_from(start.elapsed().as_nanos()).unwrap()
}

#[test]
fn a_time_from_kotlin_is_the_same_moment_here() {
    // nanoTime may count from anywhere, also from below zero.
    for zero in [0, 123_456_789_000, -7_000 * MILLI, i64::MIN / 2] {
        let (clock, start) = clock_at(zero);
        std::thread::sleep(Duration::from_millis(3));
        let there = zero + 2 * MILLI;
        let here = start + Duration::from_millis(2);
        let off = clock.instant(there).max(here) - clock.instant(there).min(here);
        assert!(off < Duration::from_millis(1), "{off:?} off from {zero}");
    }
}

#[test]
fn a_time_ahead_or_out_of_reach_is_now() {
    let (clock, _) = clock_at(0);
    for wrong in [i64::MAX, 3_600_000 * MILLI] {
        let now = Instant::now();
        let instant = clock.instant(wrong);
        assert!(instant >= now && instant <= Instant::now());
    }
}

#[test]
fn it_keeps_the_quickest_of_its_readings() {
    let start = Instant::now();
    let mut turn = 0;
    let clock = Clock::measure(|| {
        turn += 1;
        let nanos = nanos_since(start);
        // As if another thread ran in between, in every reading but one.
        if turn != 5 {
            std::thread::sleep(Duration::from_millis(4));
        }
        Ok(nanos)
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(2));
    let off = clock.instant(MILLI) - start;
    assert!(off < Duration::from_millis(2), "{off:?}");
}
