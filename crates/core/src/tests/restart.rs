use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use farhand_proto::EndReason;

use super::setup::{Device, Seen, View, pair, request, settings, start};
use crate::{Event, Role, Settings};

#[test]
fn a_restart_keeps_the_identity_and_the_pairings() {
    let (host, viewer) = pair();
    let id = host.id();
    let devices = host.node.devices();
    let Device { node, dir, .. } = host;
    drop(node);
    let (node, events, _system) = start(dir.path(), settings("another name"));
    assert_eq!(node.id(), id);
    // The first settings are only for the first start.
    assert_eq!(node.settings().device_name, "host");
    assert_eq!(node.devices(), devices);

    // Its port is another one, so only a call from its side finds the way.
    let view = Arc::new(View::new());
    let _looking = node.connect(viewer.id(), view.clone()).unwrap();
    view.log
        .wait(|seen| matches!(seen, Seen::Welcome(..)).then_some(()));
    events.wait(|event| matches!(event, Event::SessionStarted(_)).then_some(()));
}

#[test]
fn the_address_of_the_last_session_is_enough() {
    let (host, viewer) = pair();
    // One for each kind of address, and each with a port of its own.
    let sockets = viewer.node.shared().endpoint.bound_sockets();
    let ports: Vec<u16> = sockets.iter().map(SocketAddr::port).collect();
    // The first call from the viewer tells the host where it is.
    let (looking, _view) = viewer.look_at(&host);
    host.wait_started(Role::Host);
    drop(looking);
    host.wait_ended();
    let known = host.node.devices().remove(0).addresses;
    assert!(
        known.iter().any(|address| {
            let port = address.parse::<SocketAddr>().map(|address| address.port());
            port.is_ok_and(|port| ports.contains(&port))
        }),
        "{known:?} is none of {ports:?}"
    );
    host.look_at(&viewer);
}

#[test]
fn dropping_a_node_ends_everything_promptly() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    looking.set_audio(true);
    view.wait_pictures(3);
    let Device {
        node,
        events,
        system,
        ..
    } = host;
    let start = Instant::now();
    drop(node);
    assert!(start.elapsed().as_secs() < 3, "{:?}", start.elapsed());
    // Nothing of it is left, and nothing calls the app any more.
    assert_eq!(Arc::strong_count(&system), 1, "a thread still holds it");
    let told = events.all().len();
    assert_eq!(view.wait_ended(), EndReason::Closed);
    assert_eq!(events.all().len(), told);

    // A viewer that outlives its node does no harm.
    let Device { node, .. } = viewer;
    drop(node);
    looking.input(farhand_proto::InputEvent::ReleaseAll);
    assert!(looking.start_video(request()).is_err());
}

#[test]
fn a_taken_port_is_no_reason_to_give_up() {
    let taken = std::net::UdpSocket::bind(("0.0.0.0", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let device = Device::with(Settings {
        port,
        ..settings("device")
    });
    let bound = device.node.shared().endpoint.bound_sockets();
    assert!(!bound.is_empty() && bound[0].port() != port);
}

#[test]
fn settings_that_wait_for_a_restart_say_so() {
    let device = Device::new("device");
    let mut change = device.node.settings();
    change.device_name = "other".into();
    change.max_fps = 30;
    assert!(!device.node.set_settings(change.clone()).unwrap());
    change.port = 5;
    assert!(device.node.set_settings(change.clone()).unwrap());
    change.frames_in_flight = 0;
    assert!(device.node.set_settings(change).is_err());
    assert_eq!(device.node.settings().port, 5);
}
