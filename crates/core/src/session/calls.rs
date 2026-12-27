//! The threads that call the app back about a session: one for pictures, one
//! for sound, and one for everything else. None of them holds a lock.

use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{
    AudioParams, DeviceInfo, EndReason, PointerLook, PointerPicture, Rights, Screen, ScreenId,
};
use tokio::sync::{mpsc, oneshot, watch};

use crate::video::receive::PictureCall;
use crate::{Stats, ViewerEvents};

pub(crate) enum Call {
    Welcome(DeviceInfo, Rights, Vec<Screen>),
    Screens(Vec<Screen>),
    Rights(Rights),
    VideoStopped(String),
    Audio(AudioParams),
    AudioStopped(String),
    Stats(Stats),
    Refused(String),
    Pointer(PointerLook),
    PointerPicture(PointerPicture),
    OwnScreen(Option<ScreenId>),
    DarkScreen(bool),
}

/// The way to those threads. All queues are short: a slow app slows the
/// session, and never fills the memory.
#[derive(Clone)]
pub(crate) struct Calls {
    others: mpsc::Sender<Call>,
    pub pictures: mpsc::Sender<PictureCall>,
    pub packets: mpsc::Sender<Vec<u8>>,
}

impl Calls {
    pub(crate) async fn send(&self, call: Call) {
        // Closed means that the app's own code panicked in there.
        let _ = self.others.send(call).await;
    }
}

/// About a tenth of a second of sound.
const PACKETS: usize = 8;
/// An app that keeps a call for longer is left behind.
const PATIENCE: Duration = Duration::from_secs(2);

pub(crate) struct CallThreads {
    end: oneshot::Sender<EndReason>,
    done: oneshot::Receiver<()>,
}

impl CallThreads {
    pub(crate) fn start(
        events: Arc<dyn ViewerEvents>,
        audio_known: watch::Sender<bool>,
    ) -> std::io::Result<(Calls, Self)> {
        let (others, mut calls) = mpsc::channel(32);
        let (pictures, mut picture_calls) = mpsc::channel(1);
        let (packets, mut packet_calls) = mpsc::channel::<Vec<u8>>(PACKETS);
        let (end, ended) = oneshot::channel();

        let app = Arc::clone(&events);
        let pictures_done = spawn("farhand-pictures", move || {
            while let Some(call) = picture_calls.blocking_recv() {
                match call {
                    PictureCall::Params(params) => app.video(&params),
                    PictureCall::Picture(header, bytes) => app.picture(&header, &bytes),
                }
            }
        })?;
        let app = Arc::clone(&events);
        let packets_done = spawn("farhand-sound", move || {
            while let Some(packet) = packet_calls.blocking_recv() {
                app.audio_packet(&packet);
            }
        })?;
        let done = spawn("farhand-viewer", move || {
            while let Some(call) = calls.blocking_recv() {
                give(events.as_ref(), call, &audio_known);
            }
            // `ended` is the last call, so the other threads have to be done.
            let _ = pictures_done.blocking_recv();
            let _ = packets_done.blocking_recv();
            events.ended(ended.blocking_recv().unwrap_or(EndReason::Failed));
        })?;
        let calls = Calls {
            others,
            pictures,
            packets,
        };
        Ok((calls, Self { end, done }))
    }

    /// Makes the last call. Everyone who could make another has let go of
    /// their `Calls` by now, or does so as the connection ends.
    pub(crate) async fn end(self, reason: EndReason) {
        let _ = self.end.send(reason);
        let _ = tokio::time::timeout(PATIENCE, self.done).await;
    }
}

/// The receiver resolves when the thread ends.
fn spawn(
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> std::io::Result<oneshot::Receiver<()>> {
    let (done, end) = oneshot::channel::<()>();
    std::thread::Builder::new()
        .name(String::from(name))
        .spawn(move || {
            let _done = done;
            work();
        })?;
    Ok(end)
}

fn give(events: &dyn ViewerEvents, call: Call, audio_known: &watch::Sender<bool>) {
    match call {
        Call::Welcome(info, rights, screens) => events.welcome(&info, &rights, &screens),
        Call::Screens(screens) => events.screens(&screens),
        Call::Rights(rights) => events.rights(&rights),
        Call::VideoStopped(reason) => events.video_stopped(&reason),
        Call::Audio(params) => {
            events.audio(&params);
            // Now packets may follow.
            audio_known.send_replace(true);
        }
        Call::AudioStopped(reason) => events.audio_stopped(&reason),
        Call::Stats(stats) => events.stats(&stats),
        Call::Refused(reason) => events.refused(&reason),
        Call::Pointer(look) => events.pointer(look),
        Call::PointerPicture(picture) => events.pointer_picture(&picture),
        Call::OwnScreen(screen) => events.own_screen(screen),
        Call::DarkScreen(on) => events.dark_screen(on),
    }
}
