use farhand_proto::{Key, PointerButton, TouchPhase};

use super::*;
use crate::testing::{Seen, Window, buttons, desk, near, need};

const LEFT: u32 = 0x110;

#[test]
fn the_pointer_lands_where_it_is_sent() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    for (x, y) in [(0.25, 0.5), (0.0, 0.0), (1.0, 1.0), (0.731, 0.119)] {
        desk.to(x, y);
        let wanted = (f64::from(x) * 1280.0, f64::from(y) * 720.0);
        desk.window
            .see(|seen| seen.iter().any(|s| near(s, wanted.0, wanted.1)));
    }
    desk.to(0.5, 0.5);
    desk.send(InputEvent::PointerBy {
        dx: -40.0,
        dy: 25.5,
    });
    desk.window
        .see(|seen| seen.iter().any(|s| near(s, 600.0, 385.5)));
    // Nonsense from the network moves nothing far and breaks nothing.
    desk.to(f32::NAN, f32::INFINITY);
    desk.send(InputEvent::PointerBy {
        dx: f32::NAN,
        dy: 1.0,
    });
    desk.to(0.5, 0.5);
    desk.window
        .see(|seen| seen.iter().any(|s| near(s, 640.0, 360.0)));
}

#[test]
fn each_screen_gets_its_own_places_also_a_turned_one() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.sway.tell("create_output");
    desk.sway
        .tell("output HEADLESS-2 mode 800x600 transform 90 scale 2");
    let mut second = Window::open(&desk.sway.place, "HEADLESS-2");
    second.seen();
    let screens = desk.sway.desktop().screens().unwrap();
    // The numbers are the ones of the desktop the input came from.
    let second_id = desk.input.names.id("HEADLESS-2");
    assert_eq!(screens.len(), 2);
    // At the far edge of the first, which touches the second.
    desk.to(1.0, 0.5);
    desk.window
        .see(|seen| seen.iter().any(|s| near(s, 1280.0, 360.0)));
    desk.send(InputEvent::PointerTo {
        screen: second_id,
        x: 0.5,
        y: 0.25,
    });
    // 600 by 800 pixels are 300 by 400 units there.
    second.see(|seen| seen.iter().any(|s| near(s, 150.0, 100.0)));
    for turn in ["0", "180", "270", "flipped", "flipped-90", "flipped-270"] {
        desk.sway
            .tell(&format!("output HEADLESS-2 transform {turn}"));
        let sideways = turn.ends_with("90") || turn.ends_with("270");
        let size = if sideways { (300, 400) } else { (400, 300) };
        second.wait_for_size(size);
        desk.send(InputEvent::PointerTo {
            screen: second_id,
            x: 0.25,
            y: 0.9,
        });
        let (x, y) = (f64::from(size.0) * 0.25, f64::from(size.1) * 0.9);
        second.see(|seen| seen.iter().any(|s| near(s, x, y)));
    }
    desk.sway.tell("output HEADLESS-2 transform 90");
    second.wait_for_size((300, 400));
    desk.send(InputEvent::PointerTo {
        screen: second_id,
        x: 0.5,
        y: 0.25,
    });
    // Ten pixels are five units on this screen.
    desk.send(InputEvent::PointerBy { dx: 10.0, dy: 0.0 });
    second.see(|seen| seen.iter().any(|s| near(s, 155.0, 100.0)));

    desk.sway.tell("output HEADLESS-2 unplug");
    let gone = InputEvent::PointerTo {
        screen: second_id,
        x: 0.5,
        y: 0.5,
    };
    // Sway takes a moment to tell.
    crate::testing::eventually("the screen is gone", || {
        desk.input.send(&gone).is_err().then_some(())
    });
    desk.to(0.5, 0.5);
}

#[test]
fn buttons_wheels_and_fingers_arrive() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.to(0.5, 0.5);
    let all = [
        (PointerButton::Left, 0x110),
        (PointerButton::Right, 0x111),
        (PointerButton::Middle, 0x112),
        (PointerButton::Back, 0x113),
        (PointerButton::Forward, 0x114),
    ];
    for (button, code) in all {
        for down in [true, true, false, false] {
            desk.send(InputEvent::Button { button, down });
        }
        let seen = desk.window.see(|seen| buttons(seen).len() >= 2);
        assert_eq!(buttons(&seen), [(code, true), (code, false)]);
    }

    let (vertical, horizontal) = (0, 1);
    desk.send(InputEvent::Scroll { dx: 0.0, dy: 2.0 });
    let seen = desk
        .window
        .see(|seen| seen.contains(&Seen::Notches(vertical, 240)));
    assert!(seen.contains(&Seen::Axis(vertical, 30.0)), "{seen:?}");
    assert!(seen.contains(&Seen::Source(0)), "a wheel: {seen:?}");
    desk.send(InputEvent::Scroll { dx: -0.25, dy: 0.5 });
    let seen = desk
        .window
        .see(|seen| seen.contains(&Seen::Axis(vertical, 7.5)));
    assert!(seen.contains(&Seen::Axis(horizontal, -3.75)), "{seen:?}");

    // The first finger is the mouse, the second nothing.
    desk.touch(4, TouchPhase::Down, 0.25, 0.25);
    desk.touch(5, TouchPhase::Down, 0.75, 0.75);
    desk.touch(5, TouchPhase::Up, 0.75, 0.75);
    desk.touch(4, TouchPhase::Move, 0.5, 0.25);
    desk.touch(4, TouchPhase::Up, 0.5, 0.25);
    let seen = desk.window.see(|seen| buttons(seen).len() >= 2);
    assert_eq!(buttons(&seen), [(LEFT, true), (LEFT, false)]);
    let at = |event| seen.iter().position(|s| *s == event).unwrap();
    let there = seen.iter().position(|s| near(s, 320.0, 180.0)).unwrap();
    let dragged = seen.iter().position(|s| near(s, 640.0, 180.0)).unwrap();
    assert!(there < at(Seen::Button(LEFT, true)));
    assert!(at(Seen::Button(LEFT, true)) < dragged);
    assert!(dragged < at(Seen::Button(LEFT, false)));
    assert!(!seen.iter().any(|s| near(s, 960.0, 540.0)));
}

#[test]
fn everything_held_is_let_go_of_even_in_a_panic() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.to(0.5, 0.5);
    let hold = |input: &mut LinuxInput| {
        for key in [Key::SHIFT_LEFT, Key::META_LEFT, Key::D] {
            input.send(&InputEvent::Key { key, down: true }).unwrap();
        }
        let (button, down) = (PointerButton::Right, true);
        input.send(&InputEvent::Button { button, down }).unwrap();
    };
    let let_go = |seen: &[Seen]| {
        let keys = [42, 125, 32];
        let released = |code| {
            seen.iter()
                .any(|s| matches!(s, Seen::Key(c, false, _) if *c == code))
        };
        keys.into_iter().all(released) && seen.contains(&Seen::Button(0x111, false))
    };
    hold(&mut desk.input);
    desk.send(InputEvent::ReleaseAll);
    let seen = desk.window.see(let_go);
    let last = seen.iter().rev().find(|s| matches!(s, Seen::Modifiers(..)));
    assert!(matches!(last, Some(Seen::Modifiers(0, ..))), "{seen:?}");

    // Another one stays, so that the window keeps its mouse and keyboard.
    let desktop = desk.sway.desktop();
    let mut other = desktop.open_input().unwrap();
    hold(&mut other);
    drop(other);
    desk.window.see(let_go);

    let mut other = desktop.open_input().unwrap();
    let panics = std::panic::AssertUnwindSafe(move || {
        hold(&mut other);
        panic!("this one is meant to happen");
    });
    std::panic::catch_unwind(panics).unwrap_err();
    desk.window.see(let_go);
}

#[test]
fn a_desktop_that_ends_is_an_error_and_not_a_hang() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.key(Key::A, true);
    _ = desk.sway.program("swaymsg").arg("exit").output();
    let lost = crate::testing::eventually("the desktop ends", || {
        let (key, down) = (Key::B, true);
        desk.input.send(&InputEvent::Key { key, down }).err()
    });
    assert!(matches!(lost, Error::Lost(_)), "{lost:?}");
    drop(desk.input);
}
