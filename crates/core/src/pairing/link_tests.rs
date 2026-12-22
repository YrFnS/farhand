use super::*;

fn link(relay: Option<&str>) -> PairingLink {
    PairingLink {
        id: DeviceId([0xAB; 32]),
        secret: [3; 16],
        addresses: vec![
            "192.168.100.100:47800".parse().unwrap(),
            "[2001:db8::1]:47800".parse().unwrap(),
        ],
        relay: relay.map(|url| url.parse().unwrap()),
    }
}

fn same(a: &PairingLink, b: &PairingLink) {
    assert_eq!(a.id, b.id);
    assert_eq!(a.secret, b.secret);
    assert_eq!(a.addresses, b.addresses);
    assert_eq!(a.relay, b.relay);
}

#[test]
fn links_come_back_whole() {
    for relay in [None, Some("https://relay.example.org/?a=1&b=100%25")] {
        let link = link(relay);
        let text = link.format();
        same(&PairingLink::parse(&format!(" {text}\n")).unwrap(), &link);
        assert!(text.is_ascii() && text.len() < 200, "{text}");
    }
}

#[test]
fn later_fields_are_skipped_and_nonsense_is_refused() {
    let good = link(None).format();
    same(
        &PairingLink::parse(&format!("{good}&z=5")).unwrap(),
        &link(None),
    );
    let one_bad_address = good.replace("192.168.100.100", "192.168.100.1000");
    assert_eq!(
        PairingLink::parse(&one_bad_address)
            .unwrap()
            .addresses
            .len(),
        1
    );
    let bad = [
        String::new(),
        String::from("https://example.org"),
        good.replace("v=1", "v=2"),
        good.replace("&s=", "&q="),
        good.replace("&s=", "&s=A"),
        good[..60].to_owned(),
        format!("{good}&r=not a url"),
    ];
    for text in bad {
        assert!(
            matches!(PairingLink::parse(&text), Err(Error::BadLink)),
            "{text}"
        );
    }
}
