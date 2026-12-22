use super::*;

#[test]
fn everyone_in_the_network_is_reached() {
    let ip = Ipv4Addr::new(192, 168, 1, 77);
    let reach = |prefix| broadcast(ip, prefix).map(|ip| ip.octets());
    assert_eq!(reach(24), Some([192, 168, 1, 255]));
    assert_eq!(reach(22), Some([192, 168, 3, 255]));
    assert_eq!(reach(26), Some([192, 168, 1, 127]));
    assert_eq!(reach(31), None);
    assert_eq!(reach(32), None);
    assert_eq!(reach(0), None);
    assert_eq!(reach(200), None);
}

/// Whatever this PC has, reading it works and gives nothing silly.
#[cfg(windows)]
#[test]
fn this_pcs_own_cards() {
    let found = wake_targets();
    println!("{found:?}");
    assert!(found.iter().all(|target| target.mac.is_of_one_card()));
    assert!(found.iter().all(|target| !target.broadcast.is_empty()));
}
