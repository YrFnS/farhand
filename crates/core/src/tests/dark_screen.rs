use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_proto::{HostMessage, PROTOCOL, Rights, ScreenShape, ViewerMessage};

use super::fake::Done;
use super::log::eventually;
use super::raw::{Caller, Control, hello};
use super::setup::{Device, Seen, View, join, pair};
use crate::Viewer;
use crate::dark_screen::DarkScreen;

fn pair_that_can() -> (Device, Device) {
    let (host, viewer) = pair();
    host.system.dark.can.store(true, Ordering::Relaxed);
    (host, viewer)
}

/// What the viewer's app was told.
fn told(view: &View) -> Vec<bool> {
    let dark = |seen| match seen {
        Seen::DarkScreen(on) => Some(on),
        _ => None,
    };
    view.log.all().into_iter().filter_map(dark).collect()
}

fn look(viewer: &Device, host: &Device) -> (Viewer, Arc<View>) {
    let (looking, view) = viewer.look_at(host);
    eventually(|| told(&view) == [false]);
    (looking, view)
}

fn ask(looking: &Viewer, view: &View, on: bool) -> bool {
    let before = told(view).len();
    looking.set_dark_screen(on);
    eventually(|| told(view).len() > before);
    told(view)[before]
}

/// What happened to the screens since the last time.
fn screens(host: &Device) -> Vec<Done> {
    let mut all = host.system.log.all();
    all.retain(|done| {
        matches!(
            done,
            Done::Darkened | Done::Lit { .. } | Done::ScreenRemoved
        )
    });
    host.system.log.clear();
    all
}

const LOCKED: Done = Done::Lit { locked: true };

fn lit(host: &Device) -> bool {
    host.system.log.has(|done| matches!(done, Done::Lit { .. }))
}

#[test]
fn a_viewer_makes_it_dark_and_lights_it_again() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    assert!(ask(&looking, &view, true));
    // Twice changes nothing.
    assert!(ask(&looking, &view, true));
    assert_eq!(screens(&host), [Done::Darkened]);
    assert!(!ask(&looking, &view, false));
    // It is still in use, so nothing was locked, and nothing is at the end.
    assert_eq!(screens(&host), [Done::Lit { locked: false }]);
    drop(looking);
    view.wait_ended();
    eventually(|| host.node.sessions().is_empty());
    assert_eq!(screens(&host), []);
}

#[test]
fn it_is_locked_and_lit_however_the_session_ends() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    drop(looking);
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);

    // The stop key.
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    host.node.stop_all();
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);
    drop(looking);

    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    let Device { node, system, .. } = host;
    // As when farhand quits.
    drop(node);
    assert!(system.log.has(|done| *done == LOCKED));
    drop(looking);
}

#[test]
fn a_right_that_is_taken_away_ends_it() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    let looking_only = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), looking_only).unwrap();
    eventually(|| told(&view).last() == Some(&false));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);

    assert!(!ask(&looking, &view, true));
    view.log
        .wait(|seen| matches!(seen, Seen::Refused(why) if why.contains("dark")).then_some(()));
    assert_eq!(screens(&host), []);
}

#[test]
fn one_that_lights_up_by_itself_is_told_and_can_be_asked_for_again() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    host.system.dark.end("A monitor was plugged in.");
    view.log
        .wait(|seen| (*seen == Seen::Refused("A monitor was plugged in.".into())).then_some(()));
    assert_eq!(told(&view), [false, true, false]);
    // Whatever has ended it, the PC is locked then.
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);
    assert!(ask(&looking, &view, true));

    host.system.dark.busy.store(true, Ordering::Relaxed);
    ask(&looking, &view, false);
    assert!(!ask(&looking, &view, true));
    view.log.wait(|seen| {
        (*seen == Seen::Refused("Something else has the screens.".into())).then_some(())
    });
}

#[test]
fn a_second_device_waits_and_the_same_one_goes_on() {
    let (host, viewer) = pair_that_can();
    let other = Device::new("other");
    join(&host, &other);
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);

    let (jealous, seen) = look(&other, &host);
    assert!(!ask(&jealous, &seen, true));
    seen.log
        .wait(|seen| matches!(seen, Seen::Refused(why) if why.contains("Another")).then_some(()));
    // Nor can it light what isn't its own.
    ask(&jealous, &seen, false);
    drop(jealous);

    // Back after a break, before the old session is noticed to be gone.
    let (again, view_again) = look(&viewer, &host);
    assert!(ask(&again, &view_again, true));
    drop(looking);
    view.wait_ended();
    eventually(|| host.node.sessions().len() == 1);
    assert_eq!(screens(&host), [Done::Darkened]);
    drop(again);
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [LOCKED]);
}

/// The session's own task is gone then, and nobody says goodbye.
#[test]
fn a_session_that_crashes_leaves_it_locked_and_lit() {
    let (host, viewer) = pair_that_can();
    let (_looking, _view) = look(&viewer, &host);
    let shared = host.node.shared();
    let session = shared.sessions.all().remove(0);
    let (control, _hears) = tokio::sync::mpsc::channel(4);
    let dark = DarkScreen::new(shared, &session, &control);
    dark.ask(true);
    eventually(|| host.system.log.has(|done| *done == Done::Darkened));
    drop(dark);
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);
}

/// The windows go back to where people can see them.
#[test]
fn a_screen_of_its_own_goes_first() {
    let (host, viewer) = pair_that_can();
    host.system.makes_screens.store(true, Ordering::Relaxed);
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, true);
    looking.set_own_screen(Some(ScreenShape {
        width: 1080,
        height: 2400,
        scale: 200,
        fps: 60,
    }));
    view.log
        .wait(|seen| matches!(seen, Seen::OwnScreen(Some(_))).then_some(()));
    drop(looking);
    eventually(|| lit(&host));
    assert_eq!(
        screens(&host),
        [Done::Darkened, Done::ScreenRemoved, LOCKED]
    );
}

#[test]
fn a_host_that_cannot_doesnt_offer_it() {
    let (host, viewer) = pair();
    let (_looking, view) = viewer.look_at(&host);
    std::thread::sleep(Duration::from_millis(200));
    assert!(told(&view).is_empty());
}

#[test]
fn who_may_only_look_cant() {
    let host = Device::new("host");
    host.system.dark.can.store(true, Ordering::Relaxed);
    let caller = Caller::paired(&host);
    let rights = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(caller.id(), rights).unwrap();
    caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_SESSION).await;
        let (send, recv) = conn.open_bi().await.unwrap();
        let mut control = Control { conn, send, recv };
        control.tell(&hello(PROTOCOL)).await;
        control.tell(&ViewerMessage::DarkScreen(true)).await;
        loop {
            match control.hear().await {
                HostMessage::DarkScreen(on) => assert!(!on),
                HostMessage::Refused { reason } => break assert!(reason.contains("let this one")),
                _ => {}
            }
        }
    });
    assert_eq!(screens(&host), []);
}

/// The wish to light up replaces the news of the right's end where the thread
/// hasn't got to that yet.
#[test]
fn lighting_it_without_the_right_locks() {
    let (host, viewer) = pair_that_can();
    let (_looking, _view) = look(&viewer, &host);
    let shared = host.node.shared();
    let session = shared.sessions.all().remove(0);
    let (control, _hears) = tokio::sync::mpsc::channel(4);
    let dark = DarkScreen::new(shared, &session, &control);
    dark.ask(true);
    eventually(|| host.system.log.has(|done| *done == Done::Darkened));
    let looking_only = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), looking_only).unwrap();
    eventually(|| !session.rights.borrow().control);
    dark.ask(false);
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);
}

#[test]
fn a_viewer_that_stops_reading_doesnt_keep_it_dark() {
    let (host, viewer) = pair_that_can();
    let (_looking, _view) = look(&viewer, &host);
    let shared = host.node.shared();
    let session = shared.sessions.all().remove(0);
    let (control, _unread) = tokio::sync::mpsc::channel(1);
    control.try_send(HostMessage::DarkScreen(false)).unwrap();
    let dark = DarkScreen::new(shared, &session, &control);
    dark.ask(true);
    eventually(|| host.system.log.has(|done| *done == Done::Darkened));
    dark.taken();
    eventually(|| lit(&host));
    assert_eq!(screens(&host), [Done::Darkened, LOCKED]);
}
