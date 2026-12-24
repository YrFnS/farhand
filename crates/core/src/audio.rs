//! The host's sound thread, and the viewer's end of it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_platform::{AudioSource, Error, HostBackend};
use farhand_proto::{FrameError, HostMessage, Rights, StreamKind};
use iroh::endpoint::{RecvStream, SendStream};
use tokio::sync::{mpsc, watch};

use crate::endpoint::{confirmations, route};
use crate::line::{Line, SendFailed};
use crate::wanted::Wanted;
use crate::wire::{self, frame, give_up, read_message, write_bytes};

/// Sound later than this is worse than none, so it isn't sent.
const LATEST: Duration = Duration::from_millis(100);
const LOOK_UP: Duration = Duration::from_millis(50);

const NOT_ALLOWED: &str = "The other device doesn't let this one hear it.";

pub(crate) struct AudioThread {
    pub desk: Arc<Wanted<()>>,
    pub backend: Arc<dyn HostBackend>,
    pub rights: watch::Receiver<Rights>,
    pub control: mpsc::Sender<HostMessage>,
    pub line: Line,
}

enum Over {
    Changed,
    Ended,
    Lost,
    Failed(String),
}

impl AudioThread {
    pub(crate) fn run(self) {
        while let Some(((), version)) = self.desk.next() {
            let mut pause = Duration::from_millis(50);
            loop {
                let over = if self.rights.borrow().view {
                    match self.backend.open_audio() {
                        Ok(mut source) => self.play(source.as_mut(), version, &mut pause),
                        Err(Error::Lost(_)) => Over::Lost,
                        Err(error) => Over::Failed(error.to_string()),
                    }
                } else {
                    Over::Failed(String::from(NOT_ALLOWED))
                };
                match over {
                    Over::Changed => break,
                    Over::Ended => return,
                    Over::Failed(reason) => {
                        self.desk.clear(version);
                        if !self.tell(HostMessage::AudioStopped { reason }) {
                            return;
                        }
                        break;
                    }
                    // The speakers were unplugged, or something like it.
                    Over::Lost => {
                        let pokes = self.desk.pokes();
                        if !self.desk.is_current(version) {
                            break;
                        }
                        self.desk.wait(pokes, pause);
                        pause = (pause * 2).min(Duration::from_secs(1));
                    }
                }
            }
        }
    }

    fn tell(&self, message: HostMessage) -> bool {
        self.control.blocking_send(message).is_ok()
    }

    fn play(&self, source: &mut dyn AudioSource, version: u64, pause: &mut Duration) -> Over {
        if !self.tell(HostMessage::Audio(source.params())) {
            return Over::Ended;
        }
        let mut out: Option<SendStream> = None;
        let mut delay = Delay::default();
        let over = loop {
            if !self.desk.is_current(version) {
                break Over::Changed;
            }
            let packet = match source.next(LOOK_UP) {
                Ok(Some(packet)) => packet,
                Ok(None) => continue,
                Err(Error::Lost(_)) => break Over::Lost,
                Err(error) => break Over::Failed(error.to_string()),
            };
            *pause = Duration::from_millis(50);
            if !self.rights.borrow().view {
                break Over::Failed(String::from(NOT_ALLOWED));
            }
            let now = Instant::now();
            let round_trip = route(&self.line.conn).map_or(Duration::ZERO, |way| way.round_trip);
            if !delay.in_time(confirmations(&self.line.conn), now, LATEST + round_trip) {
                continue;
            }
            match self.send(&mut out, &packet.bytes) {
                Ok(()) => delay.sent(now),
                Err(SendFailed::Ended) => break Over::Ended,
                // A stream that takes nothing is full of old sound.
                Err(SendFailed::Stalled) => {
                    if let Some(mut out) = out.take() {
                        give_up(&mut out);
                    }
                }
            }
        };
        if let Some(mut out) = out {
            give_up(&mut out);
        }
        over
    }

    fn send(&self, out: &mut Option<SendStream>, packet: &[u8]) -> Result<(), SendFailed> {
        let Ok(message) = frame(&packet) else {
            // No Opus packet is that long.
            return Ok(());
        };
        self.line.wait(LATEST, async {
            let out = match out {
                Some(out) => out,
                None => out.insert(wire::open_uni(&self.line.conn, StreamKind::Audio).await?),
            };
            write_bytes(out, &message).await?;
            Ok::<_, FrameError>(())
        })
    }
}

/// Knows whether sound still gets through, by when the network last
/// confirmed anything after a packet left.
#[derive(Default)]
struct Delay {
    confirmed: u64,
    oldest: Option<Instant>,
}

impl Delay {
    fn in_time(&mut self, confirmed: u64, now: Instant, latest: Duration) -> bool {
        if confirmed != self.confirmed {
            self.confirmed = confirmed;
            self.oldest = None;
        }
        self.oldest
            .is_none_or(|oldest| now.saturating_duration_since(oldest) < latest)
    }

    fn sent(&mut self, now: Instant) {
        self.oldest.get_or_insert(now);
    }
}

/// The viewer's end: hands packets on until the stream ends. A packet the app
/// has no time for is skipped, since the next one is already here.
pub(crate) async fn receive(
    mut stream: RecvStream,
    packets: &mpsc::Sender<Vec<u8>>,
) -> Result<(), FrameError> {
    loop {
        let packet: Vec<u8> = match read_message(&mut stream).await {
            Ok(packet) => packet,
            Err(FrameError::Io(_)) => return Ok(()),
            Err(error) => return Err(error),
        };
        // Full, or closed because the session ends.
        let _ = packets.try_send(packet);
    }
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
