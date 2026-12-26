use winit::dpi::PhysicalPosition;

use super::*;

#[test]
fn a_wheel_counts_in_notches_down_and_right() {
    // One notch towards the hand: winit says the page moves up.
    let wheel = MouseScrollDelta::LineDelta(0.0, -1.0);
    assert_eq!(notches(wheel, 1.0), (0.0, 1.0));
    let touchpad = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 25.0));
    assert_eq!(notches(touchpad, 1.0), (0.0, -0.5));
    assert_eq!(notches(touchpad, 2.0), (0.0, -0.25));
}
