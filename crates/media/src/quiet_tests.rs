use super::*;

/// How many pictures go out after a first one of `first` bytes until it is
/// done, from an encoder that says nothing more.
fn silence(first: usize, share: usize, free: bool) -> u32 {
    let mut quiet = Quiet::default();
    assert!(!quiet.after(first, share, true, free));
    (1..10_000)
        .find(|_| quiet.after(10, share, false, free))
        .unwrap()
}

#[test]
fn a_free_bitrate_is_done_at_once() {
    assert_eq!(silence(150_000, 16_600, true), DONE);
    assert_eq!(silence(200_000, 2_083, true), DONE);
}

/// 60 pictures a second at 8 Mbit/s and at 1.
#[test]
fn an_encoder_that_pays_for_its_first_picture_is_waited_for() {
    assert_eq!(silence(150_000, 16_600, false), 9 + DONE_SLOWLY);
    // Over a second and a half, in which it was given up before.
    assert_eq!(silence(200_000, 2_083, false), 96 + DONE_SLOWLY);
}

#[test]
fn whatever_it_still_says_starts_the_count_again() {
    let mut quiet = Quiet::default();
    quiet.after(1000, 1000, true, false);
    for _ in 1..DONE_SLOWLY {
        assert!(!quiet.after(0, 1000, false, false));
    }
    assert!(!quiet.after(900, 1000, false, false));
    assert!(!quiet.after(0, 1000, false, false));
}
