use std::time::Duration;

use farhand_proto::{EndReason, Reach, Rights};

use super::log::{PATIENCE, eventually};
use super::raw;
use super::setup::{Device, View, join, pair, settings};
use crate::pairing::exchange::{self, Binding, By};
use crate::wire::{Close, write_message};
use crate::{Error, Event, Settings};

/// Lets one find the other, as mDNS would.
fn introduce(host: &Device, viewer: &Device) {
    let addresses = raw::addresses(host);
    viewer
        .node
        .shared()
        .nearby
        .insert(host.id(), "host", addresses);
}

fn failure(device: &Device, number: usize) -> String {
    device.events.until(|events| {
        let mut failures = events.iter().filter_map(|event| match event {
            Event::PairingFailed(reason) => Some(reason.clone()),
            _ => None,
        });
        failures.nth(number)
    })
}

#[test]
fn by_link() {
    let host = Device::with(Settings {
        new_device_rights: Rights {
            unattended: false,
            ..Rights::FIRST
        },
        ..settings("host")
    });
    let viewer = Device::new("viewer");
    let offer = host.node.open_pairing().unwrap();
    assert!(offer.link.len() < 250, "{}", offer.link);
    viewer.node.pair_with_link(&offer.link).unwrap();

    let on_host = host.wait_paired();
    let on_viewer = viewer.wait_paired();
    assert_eq!((on_host.id, on_host.name.as_str()), (viewer.id(), "viewer"));
    assert_eq!((on_viewer.id, on_viewer.name.as_str()), (host.id(), "host"));
    assert!(!on_host.rights.unattended && on_host.rights.control);
    assert_eq!(on_viewer.rights, Rights::FIRST);
    assert!(!on_viewer.addresses.is_empty());
    assert_eq!(host.node.devices(), [on_host]);

    // It was good for one device.
    host.events
        .wait(|event| (*event == Event::PairingClosed).then_some(()));
    let third = Device::new("third");
    third.node.pair_with_link(&offer.link).unwrap();
    assert!(failure(&third, 0).contains("isn't open"));
    assert!(third.node.devices().is_empty());
}

#[test]
fn by_code() {
    let (host, viewer) = (Device::new("host"), Device::new("viewer"));
    introduce(&host, &viewer);
    let nearby = viewer.node.nearby();
    let found = nearby.iter().find(|device| device.id == host.id());
    assert!(found.is_some_and(|found| !found.paired));

    let offer = host.node.open_pairing().unwrap();
    let grouped = format!(" {}-{} ", &offer.code[..4], &offer.code[4..]);
    viewer.node.pair_with_code(host.id(), &grouped).unwrap();
    host.wait_paired();
    viewer.wait_paired();
    let nearby = viewer.node.nearby();
    let found = nearby.iter().find(|device| device.id == host.id());
    assert!(found.is_some_and(|found| found.paired));
}

#[test]
fn three_wrong_codes_burn_the_offer() {
    let (host, viewer) = (Device::new("host"), Device::new("viewer"));
    introduce(&host, &viewer);
    let offer = host.node.open_pairing().unwrap();
    let wrong = if offer.code == "00000000" {
        "00000001"
    } else {
        "00000000"
    };
    for number in 0..3 {
        viewer.node.pair_with_code(host.id(), wrong).unwrap();
        assert!(failure(&viewer, number).contains("wrong"));
        assert!(failure(&host, number).contains("wrong"));
    }
    host.events
        .wait(|event| (*event == Event::PairingClosed).then_some(()));
    // Now not even the right one works.
    viewer.node.pair_with_code(host.id(), &offer.code).unwrap();
    assert!(failure(&viewer, 3).contains("isn't open"));
    assert!(host.node.devices().is_empty() && viewer.node.devices().is_empty());
}

#[test]
fn an_offer_ends_by_time_or_by_hand() {
    let (host, viewer) = (Device::new("host"), Device::new("viewer"));
    let offer = host.node.open_pairing_for(1).unwrap();
    host.events
        .wait(|event| (*event == Event::PairingClosed).then_some(()));
    viewer.node.pair_with_link(&offer.link).unwrap();
    assert!(failure(&viewer, 0).contains("isn't open"));

    let offer = host.node.open_pairing().unwrap();
    host.node.close_pairing();
    viewer.node.pair_with_link(&offer.link).unwrap();
    assert!(failure(&viewer, 1).contains("isn't open"));
    assert!(host.node.devices().is_empty());
}

#[test]
fn nonsense_is_refused_before_anyone_is_called() {
    let device = Device::new("alone");
    let own = device.node.open_pairing().unwrap().link;
    for link in ["", "https://example.org", own.as_str()] {
        assert!(matches!(
            device.node.pair_with_link(link),
            Err(Error::BadLink)
        ));
    }
    let other = farhand_proto::DeviceId([9; 32]);
    for code in ["", "1234567", "123456789", "1234567x"] {
        let result = device.node.pair_with_code(other, code);
        assert!(matches!(result, Err(Error::BadSetting(_))));
    }
    let result = device.node.pair_with_code(other, "12345678");
    assert!(matches!(result, Err(Error::Network(_))));
}

/// Someone who holds the pairing connection open without a word doesn't
/// keep others out for long, and one who only looks is told nothing.
#[test]
fn a_silent_caller_is_dropped() {
    let host = Device::new("host");
    let caller = raw::Caller::new([5; 32], &host);
    let closed = caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_PAIR).await;
        tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap()
    });
    assert_eq!(Close::of(&closed), Some(Close::NotPairing));

    host.node.open_pairing().unwrap();
    let viewer = Device::new("viewer");
    introduce(&host, &viewer);
    let closed = caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_PAIR).await;
        // Meanwhile nobody else is served.
        tokio::time::sleep(Duration::from_millis(300)).await;
        viewer.node.pair_with_code(host.id(), "12345678").unwrap();
        assert!(failure(&viewer, 0).contains("few seconds"));
        tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap()
    });
    assert_eq!(Close::of(&closed), Some(Close::End(EndReason::Failed)));
}

#[test]
fn an_unpaired_device_gets_no_session() {
    let (host, stranger) = (Device::new("host"), Device::new("stranger"));
    let view = std::sync::Arc::new(View::new());
    let result = stranger.node.connect(host.id(), view.clone());
    assert!(matches!(result, Err(Error::NotPaired)));

    // It believes to be paired, and the host doesn't.
    let caller = raw::Caller::new([5; 32], &host);
    let closed = caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_SESSION).await;
        tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap()
    });
    assert_eq!(Close::of(&closed), Some(Close::End(EndReason::Unpaired)));
    assert!(host.node.sessions().is_empty());
    assert!(
        !host
            .events
            .has(|event| matches!(event, Event::SessionStarted(_) | Event::Approval { .. }))
    );
}

#[test]
fn unpairing_ends_the_session_on_both_sides() {
    let (host, viewer) = pair();
    let (_viewer, view) = viewer.look_at(&host);
    host.wait_started(crate::Role::Host);
    host.node.unpair(viewer.id()).unwrap();
    assert_eq!(view.wait_ended(), EndReason::Unpaired);
    assert_eq!(host.wait_ended(), EndReason::Unpaired);
    assert_eq!(viewer.wait_ended(), EndReason::Unpaired);
    assert!(host.node.devices().is_empty());

    // The other side still has it on its list, and learns why.
    let again = std::sync::Arc::new(View::new());
    let _viewer = viewer.node.connect(host.id(), again.clone()).unwrap();
    assert_eq!(again.wait_ended(), EndReason::Unpaired);

    viewer.events.clear();
    host.events.clear();
    join(&host, &viewer);
    viewer.look_at(&host);
}

/// Whoever knows the code could hang up right after the host has put it on
/// its list. The owner has to hear that it is there.
#[test]
fn a_device_that_hangs_up_once_it_is_saved_is_paired() {
    let host = Device::new("host");
    let caller = raw::Caller::new([5; 32], &host);
    let offer = host.node.open_pairing().unwrap();
    caller.block_on(async {
        let conn = caller.call(farhand_proto::ALPN_PAIR).await;
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        let mut session = [0; 32];
        conn.export_keying_material(&mut session, b"farhand pairing 1", b"")
            .unwrap();
        let binding = Binding {
            joiner: caller.id(),
            offerer: host.id(),
            session,
        };
        let password = offer.code.as_bytes();
        exchange::join(&mut send, &mut recv, By::Code, password, &binding)
            .await
            .unwrap();
        // The host's own words find nobody who listens.
        recv.stop(0_u32.into()).unwrap();
        write_message(&mut send, &raw::info()).await.unwrap();
        write_message(&mut send, &Reach::default()).await.unwrap();
        eventually(|| !host.node.devices().is_empty());
        conn.close(0_u32.into(), b"");
    });
    assert_eq!(host.wait_paired().id, caller.id());
    host.events
        .wait(|event| (*event == Event::PairingClosed).then_some(()));
    let failed = |event: &Event| matches!(event, Event::PairingFailed(_));
    assert!(!host.events.has(failed), "it was called a failure");
}
