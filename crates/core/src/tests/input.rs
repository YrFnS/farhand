use std::sync::atomic::Ordering;
use std::time::Instant;

use farhand_proto::{EndReason, InputEvent, Key, PointerButton, ScreenId, StreamKind, TouchPhase};

use super::fake::Done;
use super::log::eventually;
use super::raw::Caller;
use super::setup::{Device, Seen, pair};
use crate::endpoint::HELD_FOR;
use crate::wire::{open_uni, write_message};

fn to(x: f32) -> InputEvent {
    InputEvent::PointerTo {
        screen: ScreenId(0),
        x,
        y: 0.5,
    }
}

fn button(down: bool) -> InputEvent {
    InputEvent::Button {
        button: PointerButton::Left,
        down,
    }
}

fn is_move(event: &InputEvent) -> bool {
    matches!(event, InputEvent::PointerTo { .. })
}

#[test]
fn it_arrives_in_order_and_only_moves_are_joined() {
    let (host, viewer) = pair();
    let (looking, _view) = viewer.look_at(&host);
    let start = Instant::now();
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    for number in 0..200 {
        for step in 0..20 {
            looking.input(to((number * 20 + step) as f32 / 4000.0));
        }
        looking.input(button(true));
        looking.input(button(false));
    }
    assert!(start.elapsed().as_millis() < 1000, "input() waited");
    looking.input(InputEvent::Text("end".into()));
    host.system
        .log
        .wait(|done| (*done == Done::Input(InputEvent::Text("end".into()))).then_some(()));

    let inputs = host.system.inputs();
    let clicks: Vec<_> = inputs.iter().filter(|e| !is_move(e)).cloned().collect();
    assert_eq!(clicks.len(), 401);
    assert!(
        clicks[..400]
            .chunks(2)
            .all(|two| two == [button(true), button(false)])
    );
    // Before each click the pointer is where it was last put.
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    for (number, two) in inputs
        .windows(2)
        .filter(|two| two[1] == button(true))
        .enumerate()
    {
        assert_eq!(two[0], to((number * 20 + 19) as f32 / 4000.0));
    }
}

#[test]
fn nonsense_is_cleaned_or_dropped() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    caller.block_on(async {
        let control = caller.enter().await;
        let mut stream = open_uni(&control.conn, StreamKind::Input).await.unwrap();
        let by = |dx| InputEvent::PointerBy { dx, dy: 0.0 };
        for event in [
            to(f32::NAN),
            to(-7.0),
            by(f32::NAN),
            InputEvent::Text("x".repeat(5000)),
            InputEvent::Text("end".into()),
        ] {
            write_message(&mut stream, &event).await.unwrap();
        }
        eventually(|| host.system.inputs().len() >= 2);
    });
    assert_eq!(
        host.system.inputs(),
        [to(0.0), InputEvent::Text("end".into())]
    );
}

#[test]
fn a_long_text_arrives_whole() {
    let (host, viewer) = pair();
    let (looking, _view) = viewer.look_at(&host);
    let text = "نص طويل 😀 ".repeat(2000);
    looking.input(InputEvent::Text(text.clone()));
    eventually(|| {
        let got: String = host
            .system
            .inputs()
            .iter()
            .filter_map(|event| match event {
                InputEvent::Text(part) => Some(part.as_str()),
                _ => None,
            })
            .collect();
        got == text
    });
}

#[test]
fn a_lost_sink_is_replaced_and_errors_are_told() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.input(button(true));
    eventually(|| host.system.inputs().len() == 1);
    host.system.lose_input.store(true, Ordering::Relaxed);
    looking.input(button(false));
    eventually(|| host.system.inputs() == [button(true), button(false)]);
    for _ in 0..5 {
        looking.input(InputEvent::Text("fail".into()));
    }
    looking.input(button(true));
    eventually(|| host.system.inputs().len() == 3);
    let refused = |seen: &Seen| *seen == Seen::Refused("It can't type that.".into());
    view.log.wait(|seen| refused(seen).then_some(()));
    let count = view.log.all().iter().filter(|seen| refused(seen)).count();
    assert_eq!(count, 1);
}

#[test]
fn ending_a_session_lets_go() {
    let (host, viewer) = pair();
    let (looking, _view) = viewer.look_at(&host);
    looking.input(InputEvent::Key {
        key: Key::CONTROL_LEFT,
        down: true,
    });
    looking.input(InputEvent::Touch {
        id: 1,
        phase: TouchPhase::Down,
        screen: ScreenId(0),
        x: 0.5,
        y: 0.5,
    });
    eventually(|| host.system.inputs().len() == 2);
    drop(looking);
    // The event comes when that has happened.
    host.wait_ended();
    assert_eq!(host.system.log.all().last(), Some(&Done::Released));
}

#[test]
fn a_key_that_is_held_for_long_stays_down() {
    let (host, viewer) = pair();
    let (looking, _view) = viewer.look_at(&host);
    looking.input(button(true));
    eventually(|| host.system.inputs() == [button(true)]);
    std::thread::sleep(HELD_FOR * 2);
    assert_eq!(
        host.system.log.all().last(),
        Some(&Done::Input(button(true)))
    );
}

/// The viewer vanishes without a word, as when its battery dies.
#[test]
fn a_viewer_that_vanishes_lets_go_before_its_session_ends() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    let runtime = caller.runtime.handle().clone();
    let control = runtime.block_on(async {
        let control = caller.enter().await;
        let mut stream = open_uni(&control.conn, StreamKind::Input).await.unwrap();
        write_message(&mut stream, &button(true)).await.unwrap();
        (control, stream)
    });
    eventually(|| host.system.inputs() == [button(true)]);
    let start = Instant::now();
    let Caller { runtime, .. } = caller;
    runtime.shutdown_background();
    host.system
        .log
        .wait(|done| (*done == Done::Released).then_some(()));
    assert!(start.elapsed() < HELD_FOR * 2);
    assert_eq!(host.wait_ended(), EndReason::Failed);
    drop(control);
}
