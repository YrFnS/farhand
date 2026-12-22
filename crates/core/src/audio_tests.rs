use super::*;
use crate::wire::wire_bytes;

#[test]
fn sound_waits_for_a_sign_of_life() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut delay = Delay::default();
    // Nothing is on its way, so nothing can be late.
    assert!(delay.in_time(5, at(0), LATEST));
    delay.sent(at(0));
    assert!(delay.in_time(5, at(20), LATEST));
    delay.sent(at(20));
    assert!(!delay.in_time(5, at(120), LATEST));
    // The network is back.
    assert!(delay.in_time(6, at(140), LATEST));
    delay.sent(at(140));
    assert!(delay.in_time(6, at(200), LATEST));
    // A long silence of the speakers is no trouble.
    assert!(delay.in_time(7, at(210), LATEST));
    assert!(delay.in_time(7, at(9_000), LATEST));
}

#[test]
fn a_packet_is_its_length_and_its_bytes() {
    assert_eq!(wire_bytes(&&[1_u8, 2, 3][..]), [3, 1, 2, 3]);
    assert_eq!(wire_bytes(&vec![1_u8, 2, 3]), [3, 1, 2, 3]);
}
