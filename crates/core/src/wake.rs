//! Wakes a sleeping PC. Its network card stays on and looks for one packet:
//! six bytes of ones, then its own address sixteen times.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::thread;
use std::time::Duration;

use farhand_proto::MacAddress;

use crate::{Error, PairedDevice, Result};

/// The "discard" port. The card doesn't look at it, and nothing answers.
pub(crate) const PORT: u16 = 9;
/// Wi-Fi may lose a broadcast, and nobody says so.
const TIMES: u32 = 3;
const BETWEEN: Duration = Duration::from_millis(100);

pub(crate) fn packet(mac: MacAddress) -> [u8; 102] {
    let mut packet = [0xff; 102];
    for copy in packet[6..].chunks_exact_mut(6) {
        copy.copy_from_slice(&mac.0);
    }
    packet
}

/// Sends the packets for the device to the networks its cards were in, and
/// to where it was last reached, which helps where a router still knows it.
pub(crate) fn wake(device: &PairedDevice, port: u16) -> Result<()> {
    let sends = sends(device);
    if sends.is_empty() {
        return Err(Error::Network(format!(
            "{} hasn't said yet how to wake it. That takes one connection while it is on.",
            device.name
        )));
    }
    let failed = |error| Error::Network(format!("the wake-up packet can't leave: {error}"));
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(failed)?;
    socket.set_broadcast(true).map_err(failed)?;
    let send = move || {
        // One network that this device isn't in now doesn't spoil the others.
        let results = sends
            .iter()
            .map(|(ip, mac)| socket.send_to(&packet(*mac), SocketAddr::from((*ip, port))));
        let (sent, errors): (Vec<_>, Vec<_>) = results.partition(std::result::Result::is_ok);
        match errors.into_iter().find_map(std::result::Result::err) {
            Some(error) if sent.is_empty() => Err(error),
            Some(_) | None => Ok(()),
        }
    };
    send().map_err(failed)?;
    // The rest needs nobody to wait. Without a thread once has to do.
    let _ = thread::Builder::new()
        .name(String::from("farhand-wake"))
        .spawn(move || {
            for _ in 1..TIMES {
                thread::sleep(BETWEEN);
                let _ = send();
            }
        });
    Ok(())
}

fn sends(device: &PairedDevice) -> BTreeSet<(Ipv4Addr, MacAddress)> {
    let last = device.addresses.iter().find_map(|text| {
        let address: SocketAddr = text.parse().ok()?;
        if let IpAddr::V4(ip) = address.ip().to_canonical() {
            Some(ip)
        } else {
            None
        }
    });
    let cards = device.wake.iter();
    cards
        .flat_map(|card| {
            let networks = card.broadcast.iter().copied().chain(last);
            networks.map(|ip| (ip, card.mac))
        })
        .collect()
}

#[cfg(test)]
#[path = "wake_tests.rs"]
mod tests;
