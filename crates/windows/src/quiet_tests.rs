use super::*;

const TEN: Duration = Duration::from_millis(10);

#[test]
fn a_pause_is_sent_and_silence_is_not() {
    let mut quiet = Quiet::from_the_start();
    assert!(!quiet.worth_sending(&[0.0, -0.0], TEN));
    assert!(quiet.worth_sending(&[0.0, 0.001], TEN));
    let sent = (0..100)
        .filter(|_| quiet.worth_sending(&[0.0; 2], TEN))
        .count();
    assert_eq!(sent, 30);
    assert!(quiet.worth_sending(&[-0.5], TEN));
    assert!(quiet.worth_sending(&[0.0], TEN));
}
