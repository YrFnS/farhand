use farhand_proto::{ScreenId, TouchPhase};

use super::*;

fn to(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerTo {
        screen: ScreenId(0),
        x,
        y,
    }
}

#[test]
fn places_end_up_on_the_screen() {
    assert_eq!(checked(to(-3.0, 1.5)), Some(to(0.0, 1.0)));
    assert_eq!(checked(to(0.25, f32::INFINITY)), Some(to(0.25, 1.0)));
    assert_eq!(checked(to(f32::NAN, 0.5)), None);
    let touch = InputEvent::Touch {
        id: 0,
        phase: TouchPhase::Down,
        screen: ScreenId(0),
        x: 0.5,
        y: f32::NAN,
    };
    assert_eq!(checked(touch), None);
}

#[test]
fn steps_have_a_limit() {
    let by = |dx, dy| InputEvent::PointerBy { dx, dy };
    assert_eq!(
        checked(by(1e30, f32::NEG_INFINITY)),
        Some(by(MAX_STEP, -MAX_STEP))
    );
    assert_eq!(checked(by(f32::NAN, 0.0)), None);
    let scroll = |dx, dy| InputEvent::Scroll { dx, dy };
    assert_eq!(checked(scroll(0.5, 1e9)), Some(scroll(0.5, MAX_NOTCHES)));
}

#[test]
fn long_text_is_refused_and_split_text_is_not() {
    assert_eq!(checked(InputEvent::Text("x".repeat(MAX_TEXT + 1))), None);
    assert_eq!(checked(InputEvent::Text(String::new())), None);
    let text = "نص😀".repeat(3000);
    let parts: Vec<&str> = split_text(&text).collect();
    assert!(parts.len() > 1);
    assert_eq!(parts.concat(), text);
    for part in parts {
        assert!(checked(InputEvent::Text(part.into())).is_some());
    }
}
