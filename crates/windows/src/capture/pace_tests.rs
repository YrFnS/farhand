use super::*;

/// Pictures taken in ten seconds from a screen that changes `screen` times a
/// second, each change up to a millisecond late.
fn taken(pace: u16, screen: u64) -> usize {
    let start = Instant::now();
    let mut pace = Pace::new(pace);
    let mut now = start;
    let mut count = 0;
    let mut next = 0;
    while now < start + Duration::from_secs(10) {
        now += pace.wait(now);
        // The first change that is still ahead, or has just been.
        let change = |n: u64| {
            start + Duration::from_nanos(n * 1_000_000_000 / screen + n * 7919 % 1_000_000)
        };
        while change(next + 1) <= now {
            next += 1;
        }
        now = now.max(change(next));
        next += 1;
        pace.taken(now);
        count += 1;
    }
    count
}

#[test]
fn the_pace_holds_whatever_the_screen_does() {
    assert!((598..=602).contains(&taken(60, 60)));
    assert!((595..=602).contains(&taken(60, 144)));
    assert!((299..=302).contains(&taken(30, 60)));
    assert!((598..=602).contains(&taken(120, 60)));
}

#[test]
fn after_a_rest_the_next_picture_comes_at_once() {
    let mut pace = Pace::new(50);
    let start = Instant::now();
    assert_eq!(pace.wait(start), Duration::ZERO);
    pace.taken(start);
    assert_eq!(pace.wait(start), Duration::from_millis(20));
    let later = start + Duration::from_secs(5);
    assert_eq!(pace.wait(later), Duration::ZERO);
    pace.taken(later);
    assert_eq!(pace.wait(later), Duration::from_millis(20));
}
