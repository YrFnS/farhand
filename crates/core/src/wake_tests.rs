use farhand_proto::{DeviceId, Platform, Rights, WakeTarget};

use super::*;

const MAC: MacAddress = MacAddress([0x02, 0x11, 0x22, 0x33, 0x44, 0x55]);

fn device(broadcast: Ipv4Addr, addresses: &[&str]) -> PairedDevice {
    PairedDevice {
        id: DeviceId([1; 32]),
        name: "desk".into(),
        platform: Platform::Linux,
        rights: Rights::ALL,
        addresses: addresses.iter().map(|a| String::from(*a)).collect(),
        last_seen: None,
        relays: Vec::new(),
        wake: vec![WakeTarget {
            mac: MAC,
            broadcast: vec![broadcast],
        }],
        rates: crate::Rates::default(),
    }
}

#[test]
fn the_packet_is_what_cards_look_for() {
    let packet = packet(MAC);
    assert_eq!(packet[..6], [0xff; 6]);
    assert_eq!(packet[6..].len(), 16 * 6);
    assert!(packet[6..].chunks(6).all(|copy| copy == MAC.0));
}

#[test]
fn it_goes_to_the_network_and_to_the_last_address() {
    let desk = device(
        [192, 168, 1, 255].into(),
        &["[fd00::1]:47800", "192.168.1.5:47800", "10.0.0.5:47800"],
    );
    let to: Vec<Ipv4Addr> = sends(&desk).into_iter().map(|(ip, _)| ip).collect();
    assert_eq!(
        to,
        [Ipv4Addr::new(192, 168, 1, 5), [192, 168, 1, 255].into()]
    );
}

#[test]
fn it_arrives_more_than_once() {
    let card = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    card.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let port = card.local_addr().unwrap().port();
    wake(&device(Ipv4Addr::LOCALHOST, &[]), port).unwrap();
    for _ in 0..TIMES {
        let mut bytes = [0; 200];
        let len = card.recv(&mut bytes).unwrap();
        assert_eq!(bytes[..len], packet(MAC));
    }
}

#[test]
fn a_device_that_said_nothing_cant_be_woken() {
    let mut desk = device(Ipv4Addr::LOCALHOST, &["127.0.0.1:1"]);
    desk.wake.clear();
    let error = wake(&desk, PORT).unwrap_err().to_string();
    assert!(error.contains("desk hasn't said"), "{error}");
}
