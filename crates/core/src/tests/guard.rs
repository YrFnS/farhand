//! What someone who controls a device can't get by pressing farhand's own
//! buttons on it.

use std::sync::Arc;

use farhand_proto::{EndReason, Rights};

use super::setup::{Device, Seen, View, join, pair};
use crate::{Error, Event, Role};

const NO_FILES: Rights = Rights {
    files: false,
    unattended: false,
    ..Rights::FIRST
};

fn notice(device: &Device, part: &str) {
    device
        .events
        .wait(|event| matches!(event, Event::Notice(text) if text.contains(part)).then_some(()));
}

/// Lets the device in by a yes, as its owner would.
fn let_in(host: &Device, viewer: &Device) -> (crate::Viewer, Arc<View>) {
    let view = Arc::new(View::new());
    let looking = viewer.node.connect(host.id(), view.clone()).unwrap();
    let asked = host.events.wait(|event| match event {
        Event::Approval { id, .. } => Some(*id),
        _ => None,
    });
    host.node.answer(asked, true);
    host.wait_started(Role::Host);
    (looking, view)
}

#[test]
fn who_controls_a_device_can_t_give_itself_more() {
    let (host, viewer) = pair();
    host.node.set_rights(viewer.id(), NO_FILES).unwrap();
    let (looking, view) = let_in(&host, &viewer);

    let given = host.node.set_rights(viewer.id(), Rights::FIRST);
    assert!(matches!(given, Err(Error::Controlled)), "{given:?}");
    assert_eq!(host.node.devices()[0].rights, NO_FILES);
    let mut settings = host.node.settings();
    settings.new_device_rights = NO_FILES;
    host.node.set_settings(settings.clone()).unwrap();
    settings.new_device_rights = Rights::FIRST;
    let given = host.node.set_settings(settings);
    assert!(matches!(given, Err(Error::Controlled)), "{given:?}");

    // Hanging up right after the press doesn't help.
    drop(looking);
    view.wait_ended();
    host.wait_ended();
    let given = host.node.set_rights(viewer.id(), Rights::FIRST);
    assert!(matches!(given, Err(Error::Controlled)), "{given:?}");
    // A moment later it can only be someone who is here.
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
}

#[test]
fn who_controls_a_device_can_t_pair_it_or_let_others_in() {
    let (host, viewer) = pair();
    let other = Device::new("other");
    join(&host, &other);
    host.node.set_rights(other.id(), NO_FILES).unwrap();
    let friend = Device::new("friend");
    let link = friend.node.open_pairing().unwrap().link;
    host.events.clear();
    let (looking, _view) = viewer.look_at(&host);
    host.wait_started(Role::Host);

    assert!(matches!(host.node.open_pairing(), Err(Error::Controlled)));
    let paired = host.node.pair_with_link(&link);
    assert!(matches!(paired, Err(Error::Controlled)));
    let paired = host.node.pair_with_code(friend.id(), "12345678");
    assert!(matches!(paired, Err(Error::Controlled)));

    let view = Arc::new(View::new());
    let _asking = other.node.connect(host.id(), view.clone()).unwrap();
    let asked = host.events.wait(|event| match event {
        Event::Approval { id, .. } => Some(*id),
        _ => None,
    });
    host.node.answer(asked, true);
    assert_eq!(view.wait_ended(), EndReason::NotAllowed);
    notice(&host, "was not let in");

    // Taking trust away always works, also from the one who controls.
    host.node.set_rights(viewer.id(), Rights::NONE).unwrap();
    assert!(matches!(host.node.open_pairing(), Err(Error::Controlled)));
    drop(looking);
}

/// A device that may only look could still read the code off the screen.
#[test]
fn a_pairing_code_is_never_on_a_screen_that_someone_sees() {
    let (host, viewer) = pair();
    let looking_only = Rights {
        view: true,
        unattended: true,
        ..Rights::NONE
    };
    host.node.set_rights(viewer.id(), looking_only).unwrap();
    let link = host.node.open_pairing().unwrap().link;
    host.events.clear();

    let (looking, view) = viewer.look_at(&host);
    host.events
        .wait(|event| (*event == Event::PairingClosed).then_some(()));
    notice(&host, "Pairing was closed");
    let stranger = Device::new("stranger");
    stranger.node.pair_with_link(&link).unwrap();
    stranger
        .events
        .wait(|event| matches!(event, Event::PairingFailed(_)).then_some(()));
    assert!(matches!(host.node.open_pairing(), Err(Error::Watched)));

    drop(looking);
    view.log
        .wait(|seen| matches!(seen, Seen::Ended(_)).then_some(()));
    host.wait_ended();
    host.node.open_pairing().unwrap();
}
