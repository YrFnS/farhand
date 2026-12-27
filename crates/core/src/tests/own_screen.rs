use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_proto::{HostMessage, PROTOCOL, Rights, ScreenId, ScreenShape, ViewerMessage};

use super::fake::Done;
use super::log::eventually;
use super::raw::{Caller, Control, hello};
use super::setup::{Device, Seen, View, join, pair};
use crate::Viewer;

const TALL: ScreenShape = ScreenShape {
    width: 1080,
    height: 2400,
    scale: 200,
    fps: 60,
};
const WIDE: ScreenShape = ScreenShape {
    width: 2400,
    height: 1080,
    ..TALL
};

fn pair_that_can() -> (Device, Device) {
    let (host, viewer) = pair();
    host.system.makes_screens.store(true, Ordering::Relaxed);
    (host, viewer)
}

/// What the viewer's app was told of screens of its own.
fn told(view: &View) -> Vec<Option<ScreenId>> {
    let own = |seen| match seen {
        Seen::OwnScreen(screen) => Some(screen),
        _ => None,
    };
    view.log.all().into_iter().filter_map(own).collect()
}

/// Looks at one that says it can make a screen.
fn look(viewer: &Device, host: &Device) -> (Viewer, Arc<View>) {
    let (looking, view) = viewer.look_at(host);
    eventually(|| told(&view) == [None]);
    (looking, view)
}

fn ask(looking: &Viewer, view: &View, shape: Option<ScreenShape>) -> Option<ScreenId> {
    let before = told(view).len();
    looking.set_own_screen(shape);
    eventually(|| told(view).len() > before);
    told(view)[before]
}

fn removed(host: &Device) -> bool {
    host.system.log.has(|d| *d == Done::ScreenRemoved)
}

#[test]
fn a_viewer_gets_a_screen_of_its_own_and_gives_it_back() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    assert_eq!(ask(&looking, &view, Some(TALL)), Some(ScreenId(1)));
    // It knew the screen before it heard whose it is.
    let all = view.log.all();
    let at = |find: &dyn Fn(&Seen) -> bool| all.iter().position(find).unwrap();
    let listed = at(&|seen| matches!(seen, Seen::Screens(screens) if screens.len() == 2));
    assert!(listed < at(&|seen| matches!(seen, Seen::OwnScreen(Some(_)))));

    // The phone was turned.
    assert_eq!(ask(&looking, &view, Some(WIDE)), Some(ScreenId(1)));
    let shaped = |shape| host.system.log.has(|d| *d == Done::ScreenShaped(shape));
    assert!(shaped(TALL) && shaped(WIDE));
    assert!(!removed(&host));

    assert_eq!(ask(&looking, &view, None), None);
    assert!(removed(&host));
}

#[test]
fn it_goes_with_the_session_however_that_ends() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, Some(TALL));
    drop(looking);
    eventually(|| removed(&host));

    host.system.log.clear();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, Some(TALL));
    host.node.stop_all();
    eventually(|| removed(&host));

    host.system.log.clear();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, Some(TALL));
    let Device { node, system, .. } = host;
    // As when farhand quits.
    drop(node);
    assert!(system.log.has(|d| *d == Done::ScreenRemoved));
    drop(looking);
}

#[test]
fn only_one_who_may_control_gets_one() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, Some(TALL));
    let looking_only = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), looking_only).unwrap();
    // Taken away with the right.
    eventually(|| removed(&host) && told(&view).last() == Some(&None));

    host.system.log.clear();
    assert_eq!(ask(&looking, &view, Some(TALL)), None);
    view.log.wait(|seen| {
        matches!(seen, Seen::Refused(why) if why.contains("add a screen")).then_some(())
    });
    assert!(!host.system.log.has(|d| matches!(d, Done::ScreenShaped(..))));
}

#[test]
fn a_second_device_waits_and_the_same_one_goes_on() {
    let (host, viewer) = pair_that_can();
    let other = Device::new("other");
    join(&host, &other);
    let (looking, view) = look(&viewer, &host);
    ask(&looking, &view, Some(TALL));

    let (jealous, seen) = look(&other, &host);
    assert_eq!(ask(&jealous, &seen, Some(TALL)), None);
    seen.log
        .wait(|seen| matches!(seen, Seen::Refused(why) if why.contains("Another")).then_some(()));
    drop(jealous);

    // Back after a break, before the old session is noticed to be gone.
    let (again, view_again) = look(&viewer, &host);
    assert_eq!(ask(&again, &view_again, Some(WIDE)), Some(ScreenId(1)));
    drop(looking);
    view.wait_ended();
    eventually(|| host.node.sessions().len() == 1);
    assert!(!removed(&host), "the old session took it along");
    drop(again);
    eventually(|| removed(&host));
}

#[test]
fn numbers_out_of_reason_and_a_failure_are_answered() {
    let (host, viewer) = pair_that_can();
    let (looking, view) = look(&viewer, &host);
    let huge = ScreenShape {
        width: u32::MAX,
        height: 1000,
        scale: 0,
        fps: 0,
    };
    ask(&looking, &view, Some(huge));
    host.system.log.wait(|done| match done {
        Done::ScreenShaped(shape) => {
            assert_eq!((shape.width, shape.scale, shape.fps), (8192, 50, 1));
            Some(())
        }
        _ => None,
    });
    let narrow = ScreenShape { width: 1, ..TALL };
    assert_eq!(ask(&looking, &view, Some(narrow)), None);
    view.log
        .wait(|seen| (*seen == Seen::Refused("It is too narrow.".into())).then_some(()));
    // None is left to take away.
    drop(looking);
    view.wait_ended();
    eventually(|| host.node.sessions().is_empty());
    assert!(!removed(&host));
}

#[test]
fn a_host_that_cannot_doesnt_offer_it() {
    let (host, viewer) = pair();
    let (_looking, view) = viewer.look_at(&host);
    std::thread::sleep(Duration::from_millis(200));
    assert!(told(&view).is_empty());
}

#[test]
fn who_may_not_look_isnt_told_of_the_screens() {
    let host = Device::new("host");
    host.system.makes_screens.store(true, Ordering::Relaxed);
    let caller = Caller::paired(&host);
    let blind = Rights {
        view: false,
        ..Rights::FIRST
    };
    host.node.set_rights(caller.id(), blind).unwrap();
    caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_SESSION).await;
        let (send, recv) = conn.open_bi().await.unwrap();
        let mut control = Control { conn, send, recv };
        control.tell(&hello(PROTOCOL)).await;
        control.tell(&ViewerMessage::OwnScreen(Some(TALL))).await;
        loop {
            match control.hear().await {
                HostMessage::Screens(screens) => panic!("it was told of {screens:?}"),
                HostMessage::Refused { reason } => break assert!(reason.contains("let this one")),
                _ => {}
            }
        }
    });
}
