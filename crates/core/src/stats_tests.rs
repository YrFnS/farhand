use std::time::Duration;

use super::*;

fn header(seq: u64, captured_us: u64) -> PacketHeader {
    PacketHeader {
        seq,
        key: false,
        captured_us,
        encoded_us: captured_us + 3_000,
        sent_us: captured_us + 3_100,
        len: 0,
    }
}

#[test]
fn shares_of_sorted_values() {
    let values: Vec<u64> = (1..=100).collect();
    assert_eq!(share(&values, 50), Some(51));
    assert_eq!(share(&values, 95), Some(96));
    assert_eq!(share(&[7], 95), Some(7));
    assert_eq!(share(&[], 50), None);
}

#[test]
fn a_second_is_measured_on_the_host_s_clock() {
    let clock = Clock::new();
    std::thread::sleep(Duration::from_millis(30));
    let mut meter = Meter::new(clock);
    // The host's clock is an hour ahead, and the answer took no time.
    let ahead = 3_600_000_000;
    let now = clock.now();
    meter.pong(now, now + ahead);

    let captured = clock.now() - 20_000 + ahead;
    meter.arrived(&header(0, captured), 1000);
    meter.shown(0);
    meter.shown(0);
    meter.shown(99);
    let stats = meter.take(true);
    assert_eq!(stats.encode_us, 3_000);
    // The other clock is known to half a round trip, which a busy machine makes longer than none.
    let unsure = stats.round_trip_us.div_ceil(2);
    assert!(
        (17_000 - unsure..40_000).contains(&stats.network_us),
        "{stats:?}"
    );
    assert!(
        (20_000 - unsure..45_000).contains(&stats.glass_us),
        "{stats:?}"
    );
    assert_eq!(stats.glass_us, stats.glass_worst_us);
    assert!(stats.relayed && stats.fps > 0.0 && stats.kbps > 0);

    let empty = meter.take(false);
    assert_eq!((empty.fps, empty.kbps, empty.glass_us), (0.0, 0, 0));
}

#[test]
fn an_answer_nobody_asked_for_is_ignored() {
    let mut meter = Meter::new(Clock::new());
    meter.pong(u64::MAX, 5);
    assert_eq!(meter.take(false).round_trip_us, 0);
}
