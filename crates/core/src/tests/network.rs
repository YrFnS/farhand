use std::net::UdpSocket;
use std::time::{Duration, Instant};

use iroh::Watcher;

use super::log::PATIENCE;
use super::raw::{self, Caller};
use super::setup::{Device, pair};
use crate::wire::Close;

/// With the relay off there is no server that could be asked for anything.
#[test]
fn off_means_that_nothing_outside_is_set_up() {
    let device = Device::new("alone");
    let endpoint = &device.node.shared().endpoint;
    assert!(endpoint.address_lookup().unwrap().is_empty());
    assert!(endpoint.addr().relay_urls().next().is_none());
    assert!(endpoint.home_relay_status().get().is_empty());
    let offer = device.node.open_pairing().unwrap();
    assert!(!offer.link.contains("&r="));

    // It can't even look a name up.
    let runtime = device.node.shared().runtime.clone();
    let names = endpoint.dns_resolver().unwrap().clone();
    let start = Instant::now();
    let found = runtime.block_on(async move {
        let time = Duration::from_secs(1);
        names.lookup_ipv4("example.org", time).await.is_ok()
    });
    assert!(!found, "it asked someone");
    assert!(start.elapsed() < Duration::from_millis(500), "it tried to");
}

/// Someone who keeps knocking with a key nobody knows is ignored after a
/// while, and a paired device at another address isn't.
#[test]
fn knocking_without_end_is_ignored() {
    let host = Device::new("host");
    let caller = Caller::at_one_address([7; 32], &host);
    let mut refused = 0;
    let ignored = caller.block_on(async {
        for _ in 0..20 {
            let call = caller.try_call(farhand_proto::ALPN_SESSION);
            // Shorter than a second, after which it is sent again, and by then
            // one of the earlier calls is forgiven.
            let Ok(Some(conn)) = tokio::time::timeout(Duration::from_millis(700), call).await
            else {
                if refused < 5 {
                    // Too early to be ignored: this machine is only slow.
                    continue;
                }
                return true;
            };
            let error = conn.closed().await;
            assert!(Close::of(&error).is_some());
            refused += 1;
        }
        false
    });
    assert!(ignored, "{refused} calls went through");
    assert!(refused >= 5, "only {refused} calls went through");
}

/// Anyone on the network can send a first packet in the name of a paired
/// device's address and leave it at that. The device itself still gets in.
#[test]
fn nobody_is_shut_out_by_packets_in_its_name() {
    let (host, viewer) = pair();
    let to = raw::addresses(&host)[0];
    let caller = Caller::new([7; 32], &host);
    for _ in 0..2 {
        for _ in 0..8 {
            // A socket that takes the packet, and one that sends it on once.
            let ear = UdpSocket::bind((to.ip(), 0)).unwrap();
            ear.set_read_timeout(Some(PATIENCE)).unwrap();
            let mut packet = [0; 2048];
            let len = caller.block_on(async {
                let address = ear.local_addr().unwrap();
                let calling = caller.call_at(host.id(), address);
                let _ = tokio::time::timeout(Duration::from_millis(50), calling).await;
                ear.recv(&mut packet).unwrap()
            });
            let mouth = UdpSocket::bind((to.ip(), 0)).unwrap();
            mouth.send_to(&packet[..len], to).unwrap();
        }
        // Until the host has given up on them.
        std::thread::sleep(Duration::from_millis(2100));
    }
    let start = Instant::now();
    viewer.look_at(&host);
    assert!(start.elapsed() < Duration::from_secs(2), "it had to wait");
}
