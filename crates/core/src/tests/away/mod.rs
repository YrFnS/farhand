//! Devices that can only meet at a relay.

#[cfg(target_os = "linux")]
mod lab;
mod loss;
#[cfg(target_os = "linux")]
mod nat;
mod relay;

use std::time::Duration;

use farhand_proto::{DeviceId, MacAddress, WakeTarget};
use iroh::endpoint::Builder;

use super::log::eventually;
use super::setup::{Device, Seen, View, join, pair, request, settings};
use crate::util::lock;
use crate::{Event, RelayMode, Settings};
use relay::Relay;

fn own(name: &str, relays: &[&str]) -> Settings {
    Settings {
        relay: RelayMode::Own(relays.iter().map(|url| String::from(*url)).collect()),
        ..settings(name)
    }
}

/// A device with no way to the others but its relay.
fn far_away(name: &str, relays: &[&str]) -> Device {
    Device::adjusted(own(name, relays), Builder::clear_ip_transports)
}

fn wait_stats(view: &View, relayed: bool) {
    view.log.wait(|seen| match seen {
        Seen::Stats(stats) if stats.relayed == relayed && stats.fps > 0.0 => Some(()),
        _ => None,
    });
}

fn notice(device: &Device, words: &str) -> String {
    device.events.wait(|event| match event {
        Event::Notice(text) if text.contains(words) => Some(text.clone()),
        _ => None,
    })
}

fn relays_of(device: &Device, other: DeviceId) -> Vec<String> {
    let devices = device.node.devices().into_iter();
    devices
        .filter(|device| device.id == other)
        .flat_map(|device| device.relays)
        .collect()
}

#[test]
fn a_whole_session_through_the_relay() {
    let relay = Relay::plain();
    let (host, viewer) = (
        far_away("host", &[&relay.url]),
        far_away("viewer", &[&relay.url]),
    );
    join(&host, &viewer);
    assert_eq!(relays_of(&viewer, host.id()), [relay.url.as_str()]);
    assert_eq!(relays_of(&host, viewer.id()), [relay.url.as_str()]);
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(30);
    wait_stats(&view, true);
}

/// Nobody but the paired devices themselves says where they wait. A pairing
/// link doesn't count, so they meet at one relay first, or at home.
#[test]
fn devices_with_different_relays_find_each_other() {
    let (one, other) = (Relay::plain(), Relay::plain());
    let (host, viewer) = (
        far_away("host", &[&one.url]),
        far_away("viewer", &[&one.url]),
    );
    join(&host, &viewer);
    let (looking, view) = viewer.look_at(&host);
    let settings = own("viewer", &[&other.url]);
    assert!(!viewer.node.set_settings(settings).unwrap());
    eventually(|| relays_of(&host, viewer.id()) == [other.url.as_str()]);
    drop(looking);
    view.wait_ended();
    host.wait_ended();

    let (looking, view) = viewer.look_at(&host);
    drop(looking);
    view.wait_ended();
    host.look_at(&viewer);
}

#[test]
fn a_new_relay_is_told_to_paired_devices() {
    let (old, new) = (Relay::plain(), Relay::plain());
    let (host, viewer) = (
        far_away("host", &[&old.url]),
        far_away("viewer", &[&old.url]),
    );
    join(&host, &viewer);
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(3);

    let settings = own("host", &[&new.url]);
    let restart = host.node.set_settings(settings).unwrap();
    assert!(!restart, "it took no restart");
    eventually(|| relays_of(&viewer, host.id()) == [new.url.as_str()]);
    // The session didn't notice.
    let before = view.pictures().len();
    view.wait_pictures(before + 30);
    drop(looking);
    view.wait_ended();
    host.wait_ended();

    // The old one is gone, which the viewer's own settings still name.
    drop(old);
    viewer.look_at(&host);
}

#[test]
fn on_and_off_wait_for_a_restart() {
    let relay = Relay::plain();
    let device = Device::with(own("device", &[&relay.url]));
    assert!(device.node.set_settings(settings("device")).unwrap());
    let back = own("device", &["https://relay.example.org"]);
    assert!(!device.node.set_settings(back).unwrap());

    let device = Device::new("device");
    let on = own("device", &[&relay.url]);
    assert!(device.node.set_settings(on).unwrap());
    let endpoint = &device.node.shared().endpoint;
    assert!(endpoint.addr().relay_urls().next().is_none());
}

#[test]
fn a_relay_that_isnt_there_is_noticed() {
    let relay = Relay::plain();
    let url = relay.url.clone();
    drop(relay);
    let device = Device::with(own("device", &[&url]));
    let text = notice(&device, "can't be reached");
    assert!(text.contains(&url), "{text}");
    // Once is enough.
    std::thread::sleep(Duration::from_secs(2));
    let notices = |event: &Event| matches!(event, Event::Notice(_));
    let count = device.events.all().iter().filter(|e| notices(e)).count();
    assert_eq!(count, 1);
}

#[test]
fn a_relay_with_a_list_says_who_is_missing() {
    let friend = far_away("friend", &["http://127.0.0.1:1"]);
    let relay = Relay::only_for(vec![friend.id()]);
    let stranger = Device::with(own("stranger", &[&relay.url]));
    let text = notice(&stranger, "doesn't let this device in");
    assert!(text.contains(&stranger.id().to_string()), "{text}");

    friend
        .node
        .set_settings(own("friend", &[&relay.url]))
        .unwrap();
    let status = || iroh::Watcher::get(&mut friend.node.shared().endpoint.home_relay_status());
    eventually(|| status().iter().any(|relay| relay.is_connected()));
}

#[test]
fn how_to_wake_a_device_is_told_and_kept() {
    let card = WakeTarget {
        mac: MacAddress([2, 0, 0, 0, 0, 1]),
        broadcast: vec![[192, 168, 1, 255].into()],
    };
    let host = Device::new("host");
    *lock(&host.system.wake) = vec![card.clone()];
    let viewer = Device::new("viewer");
    join(&host, &viewer);
    let wake = |on: &Device| on.node.devices()[0].wake.clone();
    assert_eq!(wake(&viewer), std::slice::from_ref(&card));
    assert_eq!(wake(&host), []);

    // Another card since, and the next session says so.
    let other = WakeTarget {
        mac: MacAddress([2, 0, 0, 0, 0, 2]),
        ..card
    };
    *lock(&host.system.wake) = vec![other.clone()];
    let (_looking, _view) = viewer.look_at(&host);
    eventually(|| wake(&viewer) == std::slice::from_ref(&other));
}

#[test]
fn without_a_relay_none_is_named() {
    let (host, viewer) = pair();
    assert!(relays_of(&viewer, host.id()).is_empty());
}
