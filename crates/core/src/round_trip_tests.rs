use super::*;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn the_lowest_round_trip_forgets() {
    let start = Instant::now();
    let mut lowest = LowestRoundTrip::new(start);
    assert_eq!(lowest.update(ms(10), start), ms(10));
    assert_eq!(lowest.update(ms(50), start + ms(5_000)), ms(10));
    assert_eq!(lowest.update(ms(50), start + ms(11_000)), ms(10));
    assert_eq!(lowest.update(ms(50), start + ms(22_000)), ms(50));
}
