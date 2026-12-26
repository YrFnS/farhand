//! A viewer that is gone can't lift its fingers.

use farhand_proto::EndReason;
use iroh::endpoint::Connection;
use tokio::time::{MissedTickBehavior, interval};

use super::host::InputDesk;
use crate::endpoint::HELD_FOR;

const LOOKS: u32 = 6;

/// Lets go of what is held down when nothing at all has come for
/// [`HELD_FOR`], signs of life included. It ends with the session only.
pub(crate) async fn let_go_in_silence(conn: &Connection, desk: &InputDesk) -> EndReason {
    let mut look = interval(HELD_FOR / LOOKS);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = 0;
    let mut quiet = 0;
    loop {
        look.tick().await;
        let now = conn.stats().udp_rx.datagrams;
        quiet = if now == heard { quiet + 1 } else { 0 };
        heard = now;
        if quiet == LOOKS {
            desk.release();
        }
    }
}
