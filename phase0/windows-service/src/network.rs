//! How soon a service can send and receive. It asks the router for its
//! network card's address, which every router answers and which stays inside
//! the home network. Nothing listens here.

use std::time::{Duration, Instant};

use windows::Win32::NetworkManagement::IpHelper::{
    GetBestRoute2, GetIfEntry2, MIB_IF_ROW2, MIB_IPFORWARD_ROW2, SendARP,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_INET};

use crate::report::say;
use crate::service::{stopping, up};

const PATIENCE: Duration = Duration::from_secs(300);

/// The router's address and the kind of the card that leads there.
fn router() -> Option<(u32, u32)> {
    // Any address outside. Windows only looks it up in its own table.
    let mut outside = SOCKADDR_INET::default();
    outside.Ipv4.sin_family = AF_INET;
    outside.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes([192, 0, 2, 1]);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut from = SOCKADDR_INET::default();
    // SAFETY: all pointers are to live records of the right kind.
    let found = unsafe {
        GetBestRoute2(
            None,
            0,
            None,
            &raw const outside,
            0,
            &raw mut route,
            &raw mut from,
        )
    };
    if found.is_err() {
        return None;
    }
    // SAFETY: an IPv4 address was asked for, so this is the part in use.
    let router = unsafe { route.NextHop.Ipv4.sin_addr.S_un.S_addr };
    let mut card = MIB_IF_ROW2 {
        InterfaceIndex: route.InterfaceIndex,
        ..MIB_IF_ROW2::default()
    };
    // SAFETY: the record is live and says which card is meant.
    let known = unsafe { GetIfEntry2(&raw mut card) }.is_ok();
    (router != 0).then_some((router, if known { card.Type } else { 0 }))
}

fn answers(router: u32) -> bool {
    let mut card = [0_u8; 8];
    let mut size = card.len() as u32;
    // SAFETY: the buffer is live and as large as `size` says.
    unsafe { SendARP(router, 0, card.as_mut_ptr().cast(), &raw mut size) == 0 }
}

pub fn watch() {
    let start = Instant::now();
    let mut routed = false;
    while start.elapsed() < PATIENCE && !stopping() {
        if let Some((router, kind)) = router() {
            let kind = match kind {
                6 => "a cable".to_owned(),
                71 => "Wi-Fi".to_owned(),
                other => format!("a card of kind {other}"),
            };
            if !routed {
                routed = true;
                say(&format!(
                    "network: a way out over {kind}, {} after Windows started",
                    up()
                ));
            }
            if answers(router) {
                say(&format!(
                    "network: the router answers over {kind}, {} after Windows started",
                    up()
                ));
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    if !stopping() {
        say("network: NO answer from the router within 5 minutes");
    }
}
