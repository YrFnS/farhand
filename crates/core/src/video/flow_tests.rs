use super::*;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn the_window_closes_and_opens() {
    let start = Instant::now();
    let mut flow = Flow::new(start);
    assert!(flow.has_room(2));
    flow.sent(0, 100, start);
    assert!(flow.has_room(2));
    assert!(!flow.has_room(1));
    flow.sent(1, 50, start + ms(5));
    assert!(!flow.has_room(2));
    assert_eq!(flow.unanswered_bytes(), 150);

    let answer = flow.answered(0, start + ms(20)).unwrap();
    assert_eq!(answer.bytes, 100);
    assert_eq!(answer.sent, start);
    assert!(flow.has_room(2));
}

#[test]
fn one_answer_counts_for_all_before_it() {
    let start = Instant::now();
    let mut flow = Flow::new(start);
    for seq in 0..3 {
        flow.sent(seq, 10, start + ms(seq));
    }
    let answer = flow.answered(2, start + ms(9)).unwrap();
    assert_eq!((answer.bytes, answer.sent), (30, start));
    assert!(flow.has_room(1));
}

#[test]
fn nonsense_opens_nothing() {
    let start = Instant::now();
    let mut flow = Flow::new(start);
    flow.sent(4, 10, start);
    assert_eq!(flow.answered(3, start), None);
    assert_eq!(flow.answered(u64::MAX, start), None);
    assert!(!flow.has_room(1));
    assert!(flow.answered(4, start).is_some());
    assert_eq!(flow.answered(4, start), None);
}

#[test]
fn silence_counts_from_the_last_sign_of_life() {
    let start = Instant::now();
    let mut flow = Flow::new(start);
    assert_eq!(flow.silence(start + ms(900)), Duration::ZERO);
    flow.sent(0, 10, start + ms(100));
    flow.sent(1, 10, start + ms(110));
    assert_eq!(flow.silence(start + ms(300)), ms(200));
    flow.answered(0, start + ms(300));
    assert_eq!(flow.silence(start + ms(350)), ms(50));
}

#[test]
fn only_a_long_way_takes_more_pictures() {
    let ms = Duration::from_millis;
    assert_eq!(window(2, ms(0), 60.0), 2);
    assert_eq!(window(2, ms(15), 60.0), 2, "Wi-Fi at home");
    assert_eq!(window(2, ms(56), 60.0), 5);
    assert_eq!(window(1, ms(56), 30.0), 2);
    assert_eq!(window(2, ms(175), 60.0), 12);
    assert_eq!(window(2, Duration::from_secs(9), 240.0), 14);
}
