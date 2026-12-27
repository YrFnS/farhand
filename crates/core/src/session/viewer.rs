//! The looking device's end of a session.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_proto::{
    DeviceId, EndReason, FrameError, HostMessage, PROTOCOL, StreamKind, ViewerMessage,
};
use iroh::endpoint::{RecvStream, SendStream};
use tokio::sync::mpsc;

use super::calls::{Call, CallThreads, Calls};
use super::handle::{Progress, ViewerHandle};
use super::{FAREWELL, Session, begin, dial, finish, heard, streams};
use crate::endpoint::{allow_streams, route};
use crate::shared::Shared;
use crate::util::{clean_name, lock};
use crate::video::receive::VideoIn;
use crate::wire::{self, Close, frame, read_message, write_bytes, write_message};
use crate::{Error, Result, Role, ViewerEvents, audio, reach, sync};

/// Two pictures' streams while one replaces the other, the same for sound,
/// and copies.
const ONE_WAY_STREAMS: u32 = 8;
const TICK: Duration = Duration::from_secs(1);

/// Starts a session, whose events tell how it goes from here on.
pub(crate) fn start(
    shared: &Arc<Shared>,
    device: DeviceId,
    events: Arc<dyn ViewerEvents>,
) -> Result<Arc<ViewerHandle>> {
    let (handle, messages) = ViewerHandle::new(
        shared.sessions.next_id(),
        shared.stop.child_token(),
        shared.clock,
    );
    let handle = Arc::new(handle);
    let audio_known = handle.audio_known.clone();
    let (calls, threads) = CallThreads::start(events, audio_known)
        .map_err(|error| Error::Network(format!("the system gave no thread: {error}")))?;
    let viewer = Viewer {
        shared: Arc::clone(shared),
        handle: Arc::clone(&handle),
        calls,
    };
    let progress = handle.progress.clone();
    shared.spawn(async move {
        let reason = viewer.run(device, messages).await;
        progress.send_replace(Progress::Over(reason));
        threads.end(reason).await;
    });
    Ok(handle)
}

struct Viewer {
    shared: Arc<Shared>,
    handle: Arc<ViewerHandle>,
    calls: Calls,
}

/// What a host that let this device in has given.
struct Entered {
    send: SendStream,
    recv: RecvStream,
    welcome: Call,
}

impl Viewer {
    async fn run(self, device: DeviceId, messages: mpsc::Receiver<ViewerMessage>) -> EndReason {
        let conn = tokio::select! {
            biased;
            () = self.handle.stop.cancelled() => return EndReason::Closed,
            conn = dial::dial(&self.shared, device) => match conn {
                Ok(conn) => conn,
                Err(reason) => return reason,
            },
        };
        let session = self.shared.sessions.add(
            self.handle.id,
            Role::Viewer,
            device,
            conn.clone(),
            self.shared.store.rights(device),
            self.handle.stop.clone(),
        );
        let Some(session) = session else {
            Close::End(EndReason::Closed).close(&conn);
            return EndReason::Failed;
        };
        // From here on changes to the pairing reach the session. This is for
        // one that was made while it was dialling.
        session.follow_store(&self.shared.store);
        if self.shared.store.device(device).is_none() {
            session.end(EndReason::Unpaired);
        }
        let entered = tokio::select! {
            biased;
            reason = session.over() => Err(reason),
            entered = self.enter(&session) => entered,
        };
        let reason = match entered {
            Ok(entered) => self.look(&session, entered, messages).await,
            Err(reason) => reason,
        };
        finish(&self.shared, &session, reason);
        // The first reason counts, and it may have been given meanwhile.
        session.reason()
    }

    async fn enter(&self, session: &Session) -> Result<Entered, EndReason> {
        let failed = |_| EndReason::Failed;
        let (mut send, mut recv) = session.conn.open_bi().await.map_err(failed)?;
        let _ = send.set_priority(wire::CONTROL_PRIORITY);
        let hello = ViewerMessage::Hello {
            protocol: PROTOCOL,
            info: self.shared.info(),
        };
        write_message(&mut send, &hello)
            .await
            .map_err(|_| EndReason::Failed)?;
        // The connection's own end says more than this stream's error, and
        // whoever waits for this looks at that first.
        match read_message(&mut recv).await {
            Ok(HostMessage::Welcome {
                protocol,
                mut info,
                rights,
                screens,
            }) => {
                if protocol != PROTOCOL {
                    return Err(EndReason::Version);
                }
                info.name = clean_name(&info.name);
                info.app_version = heard::words(&info.app_version);
                let screens = heard::screens(screens);
                session.theirs.send_replace(Some(rights));
                Ok(Entered {
                    send,
                    recv,
                    welcome: Call::Welcome(info, rights, screens),
                })
            }
            Ok(HostMessage::End(reason)) => Err(reason),
            Err(FrameError::Io(_)) => Err(session.over().await),
            Ok(
                HostMessage::Screens(_)
                | HostMessage::Rights(_)
                | HostMessage::Video(_)
                | HostMessage::VideoStopped { .. }
                | HostMessage::Audio(_)
                | HostMessage::AudioStopped { .. }
                | HostMessage::Pong { .. }
                | HostMessage::Refused { .. }
                | HostMessage::Reach(_)
                | HostMessage::Pointer(_)
                | HostMessage::PointerPicture(_)
                | HostMessage::OwnScreen(_)
                | HostMessage::DarkScreen(_),
            )
            | Err(FrameError::TooLarge(_) | FrameError::Malformed(_)) => Err(EndReason::Failed),
        }
    }

    async fn look(
        &self,
        session: &Arc<Session>,
        entered: Entered,
        messages: mpsc::Receiver<ViewerMessage>,
    ) -> EndReason {
        let Entered {
            send,
            recv,
            welcome,
        } = entered;
        allow_streams(
            &session.conn,
            ONE_WAY_STREAMS,
            crate::transfers::STREAMS + crate::folders::STREAMS,
        );
        begin(&self.shared, session);
        self.handle
            .progress
            .send_replace(Progress::Open(Arc::clone(session)));
        // Only now, for the app may send files at once, and those would make a
        // connection of their own while this one isn't open.
        self.calls.send(welcome).await;
        let writer = tokio::spawn(streams::write_control(send, messages, |message| {
            *message == ViewerMessage::Bye
        }));
        let (video, streams) = mpsc::channel(1);
        let pictures = VideoIn {
            streams,
            calls: self.calls.pictures.clone(),
            control: self.handle.control.clone(),
            meter: Arc::clone(&self.handle.meter),
        };
        let reason = tokio::select! {
            biased;
            reason = session.over() => reason,
            reason = self.read_control(session, recv) => reason,
            reason = self.send_input(session) => reason,
            _ = pictures.run() => EndReason::Failed,
            reason = self.take_streams(session, &video) => reason,
            reason = streams::two_way(&self.shared, session) => reason,
            reason = self.measure(session) => reason,
            reason = sync::send(&self.shared, session) => reason,
            reason = reach::tell(&self.shared, &self.handle.control, ViewerMessage::Reach) => reason,
            reason = super::remember_later(&self.shared, session) => reason,
        };
        session.end(reason);
        if session.conn.close_reason().is_none() {
            let told = async {
                let _ = self.handle.control.send(ViewerMessage::Bye).await;
                let _ = writer.await;
            };
            let _ = tokio::time::timeout(FAREWELL, told).await;
        }
        reason
    }

    async fn read_control(&self, session: &Session, mut from: RecvStream) -> EndReason {
        loop {
            let message = match read_message(&mut from).await {
                Ok(message) => message,
                Err(FrameError::Io(_)) => {
                    let error = tokio::time::timeout(FAREWELL, session.conn.closed()).await;
                    return error.map_or(EndReason::Failed, |error| wire::end_reason(&error));
                }
                Err(FrameError::TooLarge(_) | FrameError::Malformed(_)) => {
                    return EndReason::Failed;
                }
            };
            let call = match message {
                HostMessage::Welcome { .. } => return EndReason::Failed,
                HostMessage::Screens(screens) => Call::Screens(heard::screens(screens)),
                HostMessage::Rights(rights) => {
                    session.theirs.send_replace(Some(rights));
                    Call::Rights(rights)
                }
                // The same comes at the head of the pictures it is about, and
                // the app hears it there, in order.
                HostMessage::Video(_) => continue,
                HostMessage::VideoStopped { reason, .. } => {
                    Call::VideoStopped(heard::words(&reason))
                }
                HostMessage::Audio(_) if !self.handle.audio_wanted.load(Ordering::Relaxed) => {
                    continue;
                }
                HostMessage::Audio(params) if heard::is_audio(&params) => Call::Audio(params),
                HostMessage::Audio(_) => return EndReason::Failed,
                HostMessage::AudioStopped { reason } => {
                    self.handle.audio_known.send_replace(false);
                    Call::AudioStopped(heard::words(&reason))
                }
                HostMessage::Pong { viewer_us, host_us } => {
                    lock(&self.handle.meter).pong(viewer_us, host_us);
                    continue;
                }
                HostMessage::Pointer(look) => Call::Pointer(look),
                HostMessage::PointerPicture(picture) if picture.is_sound() => {
                    Call::PointerPicture(picture)
                }
                HostMessage::PointerPicture(_) => return EndReason::Failed,
                HostMessage::OwnScreen(screen) => Call::OwnScreen(screen),
                HostMessage::DarkScreen(on) => Call::DarkScreen(on),
                HostMessage::Refused { reason } => Call::Refused(heard::words(&reason)),
                HostMessage::End(reason) => return reason,
                HostMessage::Reach(told) => {
                    reach::heard(&self.shared, session.device, told);
                    continue;
                }
            };
            self.calls.send(call).await;
        }
    }

    async fn take_streams(
        &self,
        session: &Arc<Session>,
        video: &mpsc::Sender<RecvStream>,
    ) -> EndReason {
        loop {
            let (kind, stream) = match streams::next_one_way(session).await {
                Ok(next) => next,
                Err(reason) => return reason,
            };
            match kind {
                StreamKind::Video => {
                    if video.send(stream).await.is_err() {
                        return EndReason::Failed;
                    }
                }
                StreamKind::Audio => {
                    let mut known = self.handle.audio_known.subscribe();
                    let packets = self.calls.packets.clone();
                    let stop = session.stop.clone();
                    tokio::spawn(stop.run_until_cancelled_owned(async move {
                        if known.wait_for(|known| *known).await.is_ok() {
                            let _ = audio::receive(stream, &packets).await;
                        }
                    }));
                }
                StreamKind::Clipboard => streams::copy(&self.shared, session, stream, false),
                StreamKind::CopiedFiles => streams::copy(&self.shared, session, stream, true),
                StreamKind::Input | StreamKind::File | StreamKind::Folder => {
                    return EndReason::Failed;
                }
            }
        }
    }

    /// Input leaves as one write for all that waits. While the network takes
    /// nothing, movements join in the queue.
    async fn send_input(&self, session: &Session) -> EndReason {
        let mut stream: Option<SendStream> = None;
        loop {
            tokio::select! {
                biased;
                () = self.handle.overflow.notified() => return EndReason::Failed,
                () = self.handle.input_arrived.notified() => {}
            }
            let mut bytes = Vec::new();
            {
                let mut queue = lock(&self.handle.input);
                while let Some(event) = queue.pop() {
                    // It was checked on its way in, so it is a small message.
                    if let Ok(message) = frame(&event) {
                        bytes.extend(message);
                    }
                }
            }
            if bytes.is_empty() {
                continue;
            }
            let write = async {
                let stream = match &mut stream {
                    Some(stream) => stream,
                    None => stream.insert(wire::open_uni(&session.conn, StreamKind::Input).await?),
                };
                write_bytes(stream, &bytes).await?;
                Ok::<_, FrameError>(())
            };
            let written = tokio::select! {
                biased;
                () = self.handle.overflow.notified() => return EndReason::Failed,
                written = write => written,
            };
            if written.is_err() {
                return session.over().await;
            }
        }
    }

    /// Asks for the host's clock and tells the app how it goes, once a
    /// second.
    async fn measure(&self, session: &Session) -> EndReason {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut first = true;
        loop {
            tick.tick().await;
            if !std::mem::take(&mut first) {
                let relayed = route(&session.conn).is_some_and(|way| way.relayed);
                let stats = lock(&self.handle.meter).take(relayed);
                self.calls.send(Call::Stats(stats)).await;
            }
            let viewer_us = self.shared.clock.now();
            // Full means that the network takes nothing, and then another
            // question tells nothing either.
            let _ = self
                .handle
                .control
                .try_send(ViewerMessage::Ping { viewer_us });
        }
    }
}
