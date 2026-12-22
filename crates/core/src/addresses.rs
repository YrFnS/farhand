use std::net::{IpAddr, SocketAddr};

/// More than this makes a QR code hard to read and helps nobody.
const MOST: usize = 6;

/// Sorts out the addresses that another device could reach this one at, the
/// likeliest first.
pub(crate) fn best(addresses: impl IntoIterator<Item = SocketAddr>) -> Vec<SocketAddr> {
    let mut ranked: Vec<(u8, SocketAddr)> = addresses
        .into_iter()
        .filter_map(|address| Some((rank(address.ip())?, address)))
        .collect();
    // Only this computer can use its loopback address, so it is for when
    // there is no other.
    if ranked.iter().any(|(rank, _)| *rank < LOOPBACK) {
        ranked.retain(|(rank, _)| *rank < LOOPBACK);
    }
    ranked.sort_unstable();
    ranked.dedup();
    ranked.truncate(MOST);
    ranked.into_iter().map(|(_, address)| address).collect()
}

const LOOPBACK: u8 = 9;

fn rank(ip: IpAddr) -> Option<u8> {
    match ip.to_canonical() {
        IpAddr::V4(ip) => match ip.octets() {
            _ if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() => None,
            // What it gives itself when nobody gave it one.
            _ if ip.is_link_local() => Some(7),
            _ if ip.is_loopback() => Some(LOOPBACK),
            [192, 168, ..] => Some(0),
            [10, ..] => Some(1),
            // Tailscale and other carrier-grade ranges.
            [100, 64..=127, ..] => Some(2),
            // Docker's own networks start here, so it comes after the VPN.
            [172, 16..=31, ..] => Some(4),
            _ => Some(3),
        },
        IpAddr::V6(ip) => {
            if ip.is_unspecified() || ip.is_multicast() || ip.is_unicast_link_local() {
                // A link-local address means nothing without its interface.
                None
            } else if ip.is_loopback() {
                Some(LOOPBACK)
            } else if ip.is_unique_local() {
                Some(6)
            } else {
                Some(5)
            }
        }
    }
}

#[cfg(test)]
#[path = "addresses_tests.rs"]
mod tests;
