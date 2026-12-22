use farhand_proto::{Key, PointerButton, ScreenId};

use super::*;

fn to(x: f32) -> InputEvent {
    InputEvent::PointerTo {
        screen: ScreenId(0),
        x,
        y: 0.5,
    }
}

fn by(dx: f32) -> InputEvent {
    InputEvent::PointerBy { dx, dy: -dx }
}

fn scroll(dy: f32) -> InputEvent {
    InputEvent::Scroll { dx: 0.0, dy }
}

fn touch(id: u8, phase: TouchPhase, x: f32) -> InputEvent {
    InputEvent::Touch {
        id,
        phase,
        screen: ScreenId(0),
        x,
        y: 0.0,
    }
}

fn key(down: bool) -> InputEvent {
    InputEvent::Key { key: Key::A, down }
}

fn joined(events: impl IntoIterator<Item = InputEvent>) -> Vec<InputEvent> {
    let mut queue = InputQueue::default();
    for event in events {
        assert!(queue.push(event));
    }
    std::iter::from_fn(|| queue.pop()).collect()
}

#[test]
fn movements_join() {
    assert_eq!(joined([to(0.1), to(0.2), to(0.3)]), [to(0.3)]);
    assert_eq!(joined([by(1.0), by(2.0), by(-0.5)]), [by(2.5)]);
    assert_eq!(joined([scroll(1.0), scroll(1.0)]), [scroll(2.0)]);
}

#[test]
fn different_movements_don_t() {
    let other_screen = InputEvent::PointerTo {
        screen: ScreenId(1),
        x: 0.1,
        y: 0.5,
    };
    let events = [to(0.1), other_screen, by(1.0), scroll(1.0), by(1.0)];
    assert_eq!(joined(events.clone()), events);
}

#[test]
fn nothing_jumps_over_a_click() {
    let button = |down| InputEvent::Button {
        button: PointerButton::Left,
        down,
    };
    let events = [
        to(0.1),
        button(true),
        to(0.2),
        to(0.3),
        button(false),
        to(0.4),
    ];
    let expected = [to(0.1), button(true), to(0.3), button(false), to(0.4)];
    assert_eq!(joined(events), expected);
}

#[test]
fn keys_and_text_are_never_joined() {
    let text = || InputEvent::Text("a".into());
    let events = [key(true), key(true), key(false), text(), text()];
    assert_eq!(joined(events.clone()), events);
}

#[test]
fn two_fingers_join_apart() {
    use TouchPhase::{Down, Move, Up};
    let events = [
        touch(0, Down, 0.0),
        touch(1, Down, 0.9),
        touch(0, Move, 0.1),
        touch(1, Move, 0.8),
        touch(0, Move, 0.2),
        touch(1, Move, 0.7),
        touch(0, Up, 0.2),
        touch(1, Move, 0.6),
    ];
    let expected = [
        touch(0, Down, 0.0),
        touch(1, Down, 0.9),
        touch(0, Move, 0.2),
        touch(1, Move, 0.7),
        touch(0, Up, 0.2),
        touch(1, Move, 0.6),
    ];
    assert_eq!(joined(events), expected);
}

#[test]
fn it_is_bounded_but_moves_still_join_when_full() {
    let mut queue = InputQueue::default();
    for _ in 0..MAX_WAITING - 1 {
        assert!(queue.push(key(true)));
    }
    assert!(queue.push(to(0.1)));
    assert!(!queue.push(key(false)));
    assert!(queue.push(to(0.2)));
    assert_eq!(queue.len(), MAX_WAITING);
}
