use super::*;

fn servers(link: &PairingLink, relay: &RelayMode) -> Vec<String> {
    let address = address_in(link, relay).unwrap();
    address.relay_urls().map(ToString::to_string).collect()
}

/// Whoever wrote the link would otherwise learn that it was opened, and could
/// point this device at any web server, inside the home network too.
#[test]
fn a_link_can_t_name_a_server_nobody_picked() {
    let key = SecretKey::from_bytes(&[4; 32]);
    let link = |relay: &str| PairingLink {
        id: identity::device_id(&key),
        secret: [0; 16],
        addresses: vec!["192.168.1.2:47800".parse().unwrap()],
        relay: Some(relay.parse().unwrap()),
    };
    let own = RelayMode::Own(vec!["https://relay.example.org".into()]);
    let bad = link("http://192.168.1.1/admin");
    assert!(servers(&bad, &RelayMode::Off).is_empty());
    assert!(servers(&bad, &RelayMode::Public).is_empty());
    assert_eq!(servers(&bad, &own), ["https://relay.example.org/"]);

    let known: Vec<iroh::RelayUrl> = iroh::RelayMode::Default.relay_map().urls();
    let good = link(known[0].as_str());
    assert_eq!(servers(&good, &RelayMode::Public), [known[0].to_string()]);
    assert!(servers(&good, &RelayMode::Off).is_empty());
}

#[test]
fn a_link_leads_to_no_crowd() {
    let key = SecretKey::from_bytes(&[4; 32]);
    let link = PairingLink {
        id: identity::device_id(&key),
        secret: [0; 16],
        addresses: ["255.255.255.255:9", "224.0.0.251:5353", "10.0.0.2:47800"]
            .map(|address| address.parse().unwrap())
            .into(),
        relay: None,
    };
    let address = address_in(&link, &RelayMode::Off).unwrap();
    let direct: Vec<_> = address.ip_addrs().copied().collect();
    assert_eq!(direct, ["10.0.0.2:47800".parse().unwrap()]);
}
