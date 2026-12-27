use super::*;

#[test]
fn the_light_of_white_comes_from_thousandths() {
    // The examples in Microsoft's documentation: 80 and 160 candela.
    assert_eq!(light(1000), Some(1.0));
    assert_eq!(light(2000), Some(2.0));
    assert_eq!(light(0), None);
}

#[test]
fn a_screen_that_nobody_knows_gets_the_usual_white() {
    let mut light = Light::of("no such screen");
    assert_eq!(light.white(), USUAL);
    assert_eq!(light.white(), USUAL);
}
