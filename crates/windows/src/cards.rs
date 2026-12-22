//! The network cards that a magic packet can wake.

use std::net::Ipv4Addr;

#[cfg(windows)]
pub use ask::wake_targets;

/// What reaches everyone in the network that `ip` is in.
fn broadcast(ip: Ipv4Addr, prefix: u8) -> Option<Ipv4Addr> {
    // Networks of one or two have nobody else to reach.
    let rest = u32::MAX.checked_shr(u32::from(prefix)).unwrap_or(0);
    ((1..=30).contains(&prefix)).then(|| Ipv4Addr::from_bits(ip.to_bits() | rest))
}

#[cfg(windows)]
mod ask {
    use std::net::Ipv4Addr;

    use farhand_proto::{MacAddress, WakeTarget};
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
        IP_ADAPTER_UNICAST_ADDRESS_LH,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    use super::broadcast;

    /// Enough for a PC with many cards, as Microsoft advises.
    const FIRST_TRY: u32 = 15 * 1024;

    /// The Ethernet and Wi-Fi cards of this PC, each with the networks it is
    /// in now.
    pub fn wake_targets() -> Vec<WakeTarget> {
        let mut size = FIRST_TRY;
        // A card may be added between two calls, so try again then.
        for _ in 0..3 {
            // The records in it want 8 byte alignment.
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `buffer` has at least `size` bytes, aligned for the
            // records, and `size` is a live number that the call may change.
            let result = unsafe {
                GetAdaptersAddresses(
                    AF_INET.0.into(),
                    GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER,
                    None,
                    Some(first),
                    &raw mut size,
                )
            };
            if result == 0 {
                // SAFETY: the call succeeded, so `first` starts a list of
                // whole records inside `buffer`, which outlives this.
                return unsafe { read(first) };
            }
            if result != ERROR_BUFFER_OVERFLOW.0 {
                break;
            }
        }
        Vec::new()
    }

    /// # Safety
    /// `next` is null or a list as `GetAdaptersAddresses` leaves it, which
    /// stays where it is meanwhile.
    unsafe fn read(mut next: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<WakeTarget> {
        let mut targets = Vec::new();
        // SAFETY: the caller says that each record's `Next` is null or
        // another whole record.
        while let Some(card) = unsafe { next.as_ref() } {
            next = card.Next;
            let kinds = [IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211];
            if !kinds.contains(&card.IfType) || card.PhysicalAddressLength != 6 {
                continue;
            }
            let [a, b, c, d, e, f, ..] = card.PhysicalAddress;
            let mac = MacAddress([a, b, c, d, e, f]);
            // SAFETY: the list of addresses is part of the same answer.
            let broadcast = unsafe { networks(card.FirstUnicastAddress) };
            if mac.is_of_one_card() && !broadcast.is_empty() {
                targets.push(WakeTarget { mac, broadcast });
            }
        }
        targets
    }

    /// # Safety
    /// As for [`read`], with a card's list of addresses.
    unsafe fn networks(mut next: *const IP_ADAPTER_UNICAST_ADDRESS_LH) -> Vec<Ipv4Addr> {
        let mut networks = Vec::new();
        // SAFETY: the caller says that each record's `Next` is null or
        // another whole record.
        while let Some(address) = unsafe { next.as_ref() } {
            next = address.Next;
            // SAFETY: `lpSockaddr` is null or points to a socket address,
            // which starts with its family.
            let Some(socket) = (unsafe { address.Address.lpSockaddr.as_ref() }) else {
                continue;
            };
            if socket.sa_family != AF_INET {
                continue;
            }
            // SAFETY: the family says that it is one of these. An unaligned
            // read asks nothing about where it is.
            let socket = unsafe {
                std::ptr::read_unaligned(address.Address.lpSockaddr.cast::<SOCKADDR_IN>())
            };
            // SAFETY: every member of this union is the same four bytes, in
            // the order of the network.
            let ip = Ipv4Addr::from_bits(u32::from_be(unsafe { socket.sin_addr.S_un.S_addr }));
            networks.extend(broadcast(ip, address.OnLinkPrefixLength));
        }
        networks
    }
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
