use crate::fit::fitted;

#[test]
fn a_picture_that_fits_keeps_its_size() {
    assert_eq!(fitted(2560, 1440, None), (2560, 1440));
    assert_eq!(fitted(1280, 720, Some((2400, 1080))), (1280, 720));
}

#[test]
fn a_wide_screen_fits_the_width_and_a_tall_one_the_height() {
    assert_eq!(fitted(2560, 1440, Some((1280, 1280))), (1280, 720));
    assert_eq!(fitted(1440, 2560, Some((1280, 1280))), (720, 1280));
    assert_eq!(fitted(3440, 1440, Some((2400, 1080))), (2400, 1004));
}

#[test]
fn sides_are_even_and_never_outgrow_the_picture_or_the_fit() {
    assert_eq!(fitted(1367, 769, None), (1366, 768));
    for fit in 2..200 {
        for (w, h) in [(1366, 768), (1920, 1080), (1081, 2401), (3, 5000)] {
            let (fw, fh) = fitted(w, h, Some((fit * 13, fit * 7)));
            assert!(fw % 2 == 0 && fh % 2 == 0);
            assert!(fw <= (fit * 13).max(2) && fh <= (fit * 7).max(2));
            assert!(fw <= w.max(2) && fh <= h);
            // The shape is the same but for the rounding of one side.
            if fw > 2 && fh > 2 {
                let ideal = f64::from(h) * f64::from(fw) / f64::from(w);
                let slack = 2.0 + 2.0 * f64::from(h) / f64::from(w);
                assert!((ideal - f64::from(fh)).abs() <= slack, "{w}x{h} {fw}x{fh}");
            }
        }
    }
}

#[test]
fn nonsense_still_gives_a_size() {
    assert_eq!(fitted(0, 0, Some((0, 0))), (2, 2));
}
