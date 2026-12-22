//! The network cards that a magic packet can wake.

use std::fs;
use std::net::Ipv4Addr;
use std::path::Path;

use farhand_proto::{MacAddress, WakeTarget};
use if_addrs::IfAddr;

/// Linux' number for cards with addresses like Ethernet's. Wi-Fi has it too.
const ETHERNET: &str = "1";

/// The real cards of this PC, each with the networks it is in now. It needs
/// no desktop.
pub fn wake_targets() -> Vec<WakeTarget> {
    let networks: Vec<(String, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(address) => Some((interface.name, address.broadcast?)),
            IfAddr::V6(_) => None,
        })
        .collect();
    targets(Path::new("/sys/class/net"), &networks)
}

fn targets(cards: &Path, networks: &[(String, Ipv4Addr)]) -> Vec<WakeTarget> {
    let mut targets: Vec<WakeTarget> = fs::read_dir(cards)
        .into_iter()
        .flatten()
        .filter_map(|entry| target(&entry.ok()?.path(), networks))
        .collect();
    // The folder has no order, and the same cards are to look the same.
    targets.sort_by_key(|target| target.mac);
    targets
}

fn target(card: &Path, networks: &[(String, Ipv4Addr)]) -> Option<WakeTarget> {
    let read = |name| fs::read_to_string(card.join(name)).ok();
    // Bridges, VPNs and Docker's cards have no device behind them.
    if !card.join("device").exists() || read("type")?.trim() != ETHERNET {
        return None;
    }
    let mac = mac(read("address")?.trim())?;
    // A card in a bridge or a bond has its address there.
    let master = fs::canonicalize(card.join("master")).ok();
    let name = master.as_deref().unwrap_or(card).file_name()?.to_str()?;
    let broadcast: Vec<Ipv4Addr> = networks
        .iter()
        .filter_map(|(on, ip)| (on == name).then_some(*ip))
        .collect();
    (mac.is_of_one_card() && !broadcast.is_empty()).then_some(WakeTarget { mac, broadcast })
}

fn mac(text: &str) -> Option<MacAddress> {
    let bytes: Vec<u8> = text
        .split(':')
        .map(|byte| u8::from_str_radix(byte, 16).ok())
        .collect::<Option<_>>()?;
    Some(MacAddress(bytes.try_into().ok()?))
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
