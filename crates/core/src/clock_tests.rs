use super::*;

#[test]
fn the_quickest_answer_counts() {
    // The host's clock is 5 s ahead.
    let ahead = 5_000_000;
    let mut offset = ClockOffset::default();
    assert_eq!(offset.here(1), None);

    // 40 ms there, nothing back: half of it goes into the offset wrongly.
    assert_eq!(offset.answer(100_000, 140_000, 140_000 + ahead), 40_000);
    assert_eq!(offset.here(ahead), Some(-20_000));

    // 1 ms each way.
    offset.answer(200_000, 202_000, 201_000 + ahead);
    assert_eq!(offset.here(ahead + 7), Some(7));

    // A slow one later changes nothing.
    offset.answer(300_000, 400_000, 390_000 + ahead);
    assert_eq!(offset.here(ahead + 7), Some(7));
}

#[test]
fn it_works_when_the_host_is_behind_and_forgets_old_samples() {
    let mut offset = ClockOffset::default();
    offset.answer(1_000_000, 1_000_100, 50);
    assert_eq!(offset.here(50), Some(1_000_050));
    for at in 0..u64::try_from(ClockOffset::KEEP).unwrap() {
        let asked = 2_000_000 + at * 1_000_000;
        offset.answer(asked, asked + 10_000, asked + 5_000);
    }
    assert_eq!(offset.here(123), Some(123));
}
