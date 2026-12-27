use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use farhand_proto::{EndReason, InputEvent, Key, Rights, StreamKind, ViewerMessage};

use super::fake::Done;
use super::log::{PATIENCE, eventually};
use super::raw::{Caller, hello};
use super::setup::{Device, Seen, View, pair, request};
use crate::wire::{Close, open_uni, write_bytes};
use crate::{ApprovalId, Event, Role};

fn key(down: bool) -> InputEvent {
    InputEvent::Key { key: Key::A, down }
}

fn approval(device: &Device) -> ApprovalId {
    device.events.wait(|event| match event {
        Event::Approval { id, .. } => Some(*id),
        _ => None,
    })
}

fn approval_is_over(device: &Device, asked: ApprovalId) {
    device
        .events
        .wait(|event| (*event == Event::ApprovalOver(asked)).then_some(()));
}

fn attended(host: &Device, viewer: &Device) {
    let rights = Rights {
        unattended: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), rights).unwrap();
}

#[test]
fn a_session_begins_and_ends_on_both_sides() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    let welcome = view.log.all().remove(0);
    let Seen::Welcome(info, rights, screens) = welcome else {
        panic!("{welcome:?}")
    };
    assert_eq!(info.name, "host");
    assert_eq!(rights, Rights::FIRST);
    assert_eq!(screens.len(), 1);

    let hosted = host.wait_started(Role::Host);
    assert_eq!(
        (hosted.device, hosted.name.as_str()),
        (viewer.id(), "viewer")
    );
    let looked = viewer.wait_started(Role::Viewer);
    assert_eq!(looked.id, looking.id());
    assert_eq!(host.node.sessions(), [hosted]);
    assert_eq!(viewer.node.sessions(), [looked]);

    drop(looking);
    assert_eq!(view.wait_ended(), EndReason::Closed);
    assert_eq!(host.wait_ended(), EndReason::Closed);
    assert_eq!(viewer.wait_ended(), EndReason::Closed);
    assert!(host.node.sessions().is_empty() && viewer.node.sessions().is_empty());
    assert_eq!(view.log.all().last(), Some(&Seen::Ended(EndReason::Closed)));
}

#[test]
fn someone_has_to_say_yes() {
    let (host, viewer) = pair();
    attended(&host, &viewer);
    let view = Arc::new(View::new());
    let _looking = viewer.node.connect(host.id(), view.clone()).unwrap();
    let asked = approval(&host);
    assert!(view.log.all().is_empty() && host.node.sessions().is_empty());
    host.node.answer(asked, true);
    view.log
        .wait(|seen| matches!(seen, Seen::Welcome(..)).then_some(()));
    approval_is_over(&host, asked);
    host.wait_started(Role::Host);
}

#[test]
fn a_no_and_silence_are_both_no() {
    let (host, viewer) = pair();
    attended(&host, &viewer);
    host.change(|settings| settings.approval_seconds = 1);
    for say_no in [true, false] {
        host.events.clear();
        let view = Arc::new(View::new());
        let _looking = viewer.node.connect(host.id(), view.clone()).unwrap();
        let asked = approval(&host);
        if say_no {
            host.node.answer(asked, false);
        }
        assert_eq!(view.wait_ended(), EndReason::NotAllowed);
        approval_is_over(&host, asked);
        // Too late.
        host.node.answer(asked, true);
        assert!(
            !host
                .events
                .has(|event| matches!(event, Event::SessionStarted(_)))
        );
    }
}

#[test]
fn a_question_goes_away_with_the_one_who_asked() {
    let (host, viewer) = pair();
    attended(&host, &viewer);
    let view = Arc::new(View::new());
    let looking = viewer.node.connect(host.id(), view.clone()).unwrap();
    let asked = approval(&host);
    looking.end();
    approval_is_over(&host, asked);
    assert_eq!(view.wait_ended(), EndReason::Closed);
}

#[test]
fn unattended_access_is_a_yes_and_unpairing_a_no() {
    let (host, viewer) = pair();
    attended(&host, &viewer);
    let view = Arc::new(View::new());
    let looking = viewer.node.connect(host.id(), view.clone()).unwrap();
    approval(&host);
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    view.log
        .wait(|seen| matches!(seen, Seen::Welcome(..)).then_some(()));
    drop(looking);
    host.wait_ended();

    attended(&host, &viewer);
    host.events.clear();
    let view = Arc::new(View::new());
    let _looking = viewer.node.connect(host.id(), view.clone()).unwrap();
    let asked = approval(&host);
    host.node.unpair(viewer.id()).unwrap();
    assert_eq!(view.wait_ended(), EndReason::Unpaired);
    approval_is_over(&host, asked);
}

#[test]
fn stop_all_ends_only_what_is_hosted() {
    let (host, viewer) = pair();
    let (_a, on_host) = viewer.look_at(&host);
    let (_b, on_viewer) = host.look_at(&viewer);
    host.wait_started(Role::Host);
    let start = Instant::now();
    host.node.stop_all();
    assert_eq!(on_host.wait_ended(), EndReason::Stopped);
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(host.wait_ended(), EndReason::Stopped);
    let left = host.node.sessions();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].role, Role::Viewer);
    assert!(!on_viewer.log.has(|seen| matches!(seen, Seen::Ended(_))));
}

#[test]
fn the_host_can_end_one_session() {
    let (host, viewer) = pair();
    let (_looking, view) = viewer.look_at(&host);
    let hosted = host.wait_started(Role::Host);
    host.node.end(hosted.id);
    assert_eq!(view.wait_ended(), EndReason::Stopped);
}

#[test]
fn view_is_checked_at_the_start_and_while_it_runs() {
    let (host, viewer) = pair();
    let blind = Rights {
        view: false,
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), blind).unwrap();
    let (looking, view) = viewer.look_at(&host);
    let first = view.log.all().remove(0);
    assert!(matches!(first, Seen::Welcome(_, rights, screens)
        if rights == blind && screens.is_empty()));
    looking.start_video(request()).unwrap();
    let stopped = |seen: &Seen| matches!(seen, Seen::VideoStopped(_)).then_some(());
    view.log.wait(stopped);
    looking.set_audio(true);
    view.log
        .wait(|seen| matches!(seen, Seen::AudioStopped(_)).then_some(()));
    assert!(host.system.log.all().is_empty(), "nothing was opened");

    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    view.log
        .wait(|seen| (*seen == Seen::Rights(Rights::FIRST)).then_some(()));
    view.log
        .wait(|seen| matches!(seen, Seen::Screens(s) if s.len() == 1).then_some(()));
    looking.start_video(request()).unwrap();
    looking.set_audio(true);
    view.wait_pictures(5);
    view.log
        .wait(|seen| matches!(seen, Seen::AudioPacket(_)).then_some(()));

    view.log.clear();
    host.node.set_rights(viewer.id(), blind).unwrap();
    view.log.wait(stopped);
    host.system
        .log
        .wait(|done| (*done == Done::VideoClosed).then_some(()));
    host.system
        .log
        .wait(|done| (*done == Done::AudioClosed).then_some(()));
    // The last ones may still be on their way.
    std::thread::sleep(Duration::from_millis(300));
    let made = view.pictures().len();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(view.pictures().len(), made, "pictures went on");
    // The session itself goes on.
    assert_eq!(host.node.sessions().len(), 1);
}

#[test]
fn control_is_checked_and_what_is_held_is_released() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.input(key(true));
    eventually(|| host.system.inputs() == [key(true)]);

    let hands_off = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), hands_off).unwrap();
    host.system
        .log
        .wait(|done| (*done == Done::Released).then_some(()));
    looking.input(key(false));
    view.log
        .wait(|seen| matches!(seen, Seen::Refused(_)).then_some(()));
    assert_eq!(host.system.inputs(), [key(true)]);

    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    view.log
        .wait(|seen| (*seen == Seen::Rights(Rights::FIRST)).then_some(()));
    looking.input(key(true));
    eventually(|| host.system.inputs().len() == 2);
}

#[test]
fn a_system_that_needs_time_gets_its_input_before_the_first_event() {
    let (host, viewer) = pair();
    host.system.early_input.store(true, Ordering::Relaxed);
    let opened = || {
        let all = host.system.log.all();
        all.iter()
            .filter(|done| **done == Done::InputOpened)
            .count()
    };
    let (looking, _view) = viewer.look_at(&host);
    eventually(|| opened() == 1);
    looking.input(key(true));
    eventually(|| host.system.inputs() == [key(true)]);
    assert_eq!(opened(), 1);

    // Only while the other device may control this one.
    let hands_off = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), hands_off).unwrap();
    host.system
        .log
        .wait(|done| (*done == Done::Released).then_some(()));
    assert_eq!(opened(), 1);
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    eventually(|| opened() == 2);
}

/// What the host reads from someone who doesn't keep to the protocol.
#[test]
fn broken_callers_are_hung_up_on() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    let closed = |conn: iroh::endpoint::Connection| {
        caller.block_on(async {
            let error = tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap();
            Close::of(&error)
        })
    };

    // Another version, and something else than a greeting.
    for (first, reason) in [
        (hello(99), EndReason::Version),
        (ViewerMessage::StopVideo, EndReason::Failed),
    ] {
        let conn = caller.block_on(async {
            let conn = caller.call(farhand_proto::ALPN_SESSION).await;
            let (mut send, _recv) = conn.open_bi().await.unwrap();
            crate::wire::write_message(&mut send, &first).await.unwrap();
            conn
        });
        assert_eq!(closed(conn), Some(Close::End(reason)));
    }

    // Too long a message, a second greeting, a stream that isn't theirs.
    for number in 0..3 {
        let conn = caller.block_on(async {
            let mut control = caller.enter().await;
            match number {
                0 => {
                    let long = u32::MAX.to_le_bytes();
                    write_bytes(&mut control.send, &long).await.unwrap();
                }
                1 => control.tell(&hello(farhand_proto::PROTOCOL)).await,
                _ => {
                    open_uni(&control.conn, StreamKind::Video).await.unwrap();
                }
            }
            control.conn
        });
        assert_eq!(
            closed(conn),
            Some(Close::End(EndReason::Failed)),
            "number {number}"
        );
    }
    eventually(|| host.node.sessions().is_empty());
}

#[test]
fn a_device_can_t_open_sessions_without_end() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    caller.block_on(async {
        let mut open = Vec::new();
        for _ in 0..4 {
            open.push(caller.enter().await);
        }
        let conn = caller.call(farhand_proto::ALPN_SESSION).await;
        let error = tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap();
        assert_eq!(Close::of(&error), Some(Close::Busy));
    });
}

#[test]
fn unpairing_ends_a_session_also_when_it_can_t_be_saved() {
    let (host, viewer) = pair();
    let (_looking, view) = viewer.look_at(&host);
    // Where it was reached may be on its way to the disk under this name.
    let blocked = host.dir.path().join("data/devices.json.new");
    eventually(|| std::fs::create_dir(&blocked).is_ok());
    assert!(host.node.unpair(viewer.id()).is_err());
    assert_eq!(view.wait_ended(), EndReason::Unpaired);
    assert!(host.node.devices().is_empty());
}
