//! A device behind a router of its own, which lets in only what answers it.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use farhand_proto::EndReason;

use super::log::eventually;
use super::raw::Caller;
use super::setup::{Device, View, pair, settings, start};

/// Passes on what one device sends to `to`, from a port of its own, and lets
/// back in only what comes from there. Ends with the test's process.
struct Router {
    /// Where the device inside finds the other one.
    inside: SocketAddr,
    /// Where the other one sees the device inside.
    outside: SocketAddr,
}

impl Router {
    fn before(to: u16) -> Self {
        let [inner, outer] = [(); 2].map(|()| UdpSocket::bind("127.0.0.1:0").unwrap());
        // As strict as a real one: what comes from elsewhere is dropped.
        outer.connect(("127.0.0.1", to)).unwrap();
        let router = Self {
            inside: inner.local_addr().unwrap(),
            outside: outer.local_addr().unwrap(),
        };
        let (inner_too, outer_too) = (inner.try_clone().unwrap(), outer.try_clone().unwrap());
        thread::spawn(move || {
            let mut packet = [0; 2048];
            let mut device = None;
            loop {
                if let Ok((size, from)) = inner.recv_from(&mut packet) {
                    if device.replace(from).is_none() {
                        let (inner, outer) = (
                            inner_too.try_clone().unwrap(),
                            outer_too.try_clone().unwrap(),
                        );
                        thread::spawn(move || {
                            let mut packet = [0; 2048];
                            loop {
                                if let Ok(size) = outer.recv(&mut packet) {
                                    let _ = inner.send_to(&packet[..size], from);
                                }
                            }
                        });
                    }
                    let _ = outer.send(&packet[..size]);
                }
            }
        });
        router
    }
}

fn port(device: &Device) -> u16 {
    let sockets = device.node.shared().endpoint.bound_sockets();
    let v4 = sockets.iter().find(|socket| socket.is_ipv4());
    v4.unwrap().port()
}

/// On other ports than when they were paired, so neither knows the way.
fn again(device: Device) -> Device {
    let Device { node, dir, .. } = device;
    drop(node);
    let (node, events, system) = start(dir.path(), settings("again"));
    Device {
        node,
        events,
        system,
        dir,
    }
}

#[test]
fn a_device_behind_its_own_router_is_called_back() {
    let (pc, phone) = pair();
    let (pc, phone) = (again(pc), again(phone));
    let view = Arc::new(View::new());
    let _lost = pc.node.connect(phone.id(), Arc::clone(&view) as _).unwrap();
    assert_eq!(view.wait_ended(), EndReason::Failed);

    let router = Router::before(port(&pc));
    let shared = phone.node.shared();
    shared.store.seen(pc.id(), &[router.inside]).unwrap();
    phone.node.network_changed();
    eventually(|| pc.node.shared().knocks.from(phone.id()) == Some(router.outside));
    let (_looking, _view) = pc.look_at(&phone);
}

#[test]
fn a_knock_is_answered_only_for_a_paired_device() {
    let host = Device::new("host");
    let paired = Caller::paired(&host);
    paired.block_on(async {
        let conn = paired.call(farhand_proto::ALPN_KNOCK).await;
        let start = Instant::now();
        let error = conn.closed().await;
        assert!(start.elapsed() < Duration::from_secs(1));
        let seen = crate::knock::seen_at(&error).unwrap();
        assert_eq!(host.node.shared().knocks.from(paired.id()), Some(seen));
    });
    assert!(host.node.sessions().is_empty());

    let stranger = Caller::new([7; 32], &host);
    stranger.block_on(async {
        let conn = stranger.call(farhand_proto::ALPN_KNOCK).await;
        assert_eq!(crate::knock::seen_at(&conn.closed().await), None);
    });
    assert_eq!(host.node.shared().knocks.from(stranger.id()), None);
}

/// Then nothing has to be kept open.
#[test]
fn without_a_router_a_device_is_seen_at_its_own_address() {
    let (host, viewer) = pair();
    eventually(|| host.node.shared().knocks.from(viewer.id()).is_some());
    let seen = host.node.shared().knocks.from(viewer.id()).unwrap();
    assert!(crate::endpoint::is_own(
        &viewer.node.shared().endpoint,
        seen
    ));
    let router = Router::before(1);
    assert!(!crate::endpoint::is_own(
        &viewer.node.shared().endpoint,
        router.outside
    ));
}
