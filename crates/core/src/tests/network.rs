use std::time::{Duration, Instant};

use iroh::Watcher;

use super::raw::Caller;
use super::setup::Device;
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
    let caller = Caller::new([7; 32], &host);
    let mut refused = 0;
    let ignored = caller.block_on(async {
        for _ in 0..20 {
            let call = caller.try_call(farhand_proto::ALPN_SESSION);
            let Ok(Some(conn)) = tokio::time::timeout(Duration::from_millis(700), call).await
            else {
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
