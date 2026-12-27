//! The controlled device's end of a session.

use std::sync::Arc;

use farhand_proto::{
    EndReason, FrameError, HostMessage, PROTOCOL, Rights, Screen, ScreenShape, StreamKind,
    ViewerMessage,
};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::streams::{self, PROMPT};
use super::worker::Worker;
use super::{FAREWELL, Session, asks, begin, finish};
use crate::audio::AudioThread;
use crate::input::host::{InputDesk, InputThread, read};
use crate::input::silence::let_go_in_silence;
use crate::line::Line;
use crate::own_screen::ScreenThread;
use crate::shared::Shared;
use crate::video::desk::VideoDesk;
use crate::video::send::VideoThread;
use crate::wanted::Wanted;
use crate::wire::{Close, read_message, write_message};
use crate::{PairedDevice, Role, reach, sync};

/// Input, and a copy with the newer one that replaces it.
const ONE_WAY_STREAMS: u32 = 4;

/// Serves a paired device that called, until the session is over.
pub(crate) async fn run(shared: Arc<Shared>, conn: Connection, device: PairedDevice) {
    let session = shared.sessions.add(
        shared.sessions.next_id(),
        Role::Host,
        device.id,
        conn.clone(),
        device.rights,
        shared.stop.child_token(),
    );
    let Some(session) = session else {
        Close::Busy.close(&conn);
        return;
    };
    // It may have been unpaired, or its rights changed, between the look at
    // the list and now. From here on changes reach the session.
    if shared.store.device(device.id).is_none() {
        finish(&shared, &session, EndReason::Unpaired);
        return;
    }
    session.follow_store(&shared.store);

    let entered = tokio::select! {
        biased;
        reason = session.over() => Err(reason),
        entered = enter(&shared, &session, &device) => entered,
    };
    let reason = match entered {
        Ok(entered) => serve(&shared, &session, entered).await,
        Err(reason) => reason,
    };
    finish(&shared, &session, reason);
}

/// Checks the version, asks whoever is here if need be, and says welcome.
async fn enter(
    shared: &Shared,
    session: &Session,
    device: &PairedDevice,
) -> Result<Entered, EndReason> {
    let hello = async {
        let (send, mut recv) = session.conn.accept_bi().await.ok()?;
        let hello: ViewerMessage = read_message(&mut recv).await.ok()?;
        Some((send, recv, hello))
    };
    let (mut send, recv, hello) = tokio::time::timeout(PROMPT, hello)
        .await
        .ok()
        .flatten()
        .ok_or(EndReason::Failed)?;
    let ViewerMessage::Hello { protocol, .. } = hello else {
        return Err(EndReason::Failed);
    };
    if protocol != PROTOCOL {
        return Err(EndReason::Version);
    }
    if !session.rights.borrow().unattended {
        let time = shared.store.settings().approval_seconds;
        let time = std::time::Duration::from_secs(time.into());
        let name = device.name.clone();
        if !shared
            .approvals
            .ask(session, name, time, &shared.events)
            .await
        {
            return Err(EndReason::NotAllowed);
        }
    }
    let rights = *session.rights.borrow();
    let screens = screens(shared, rights).await;
    let welcome = HostMessage::Welcome {
        protocol: PROTOCOL,
        info: shared.info(),
        rights,
        screens: screens.clone(),
    };
    let _ = send.set_priority(crate::wire::CONTROL_PRIORITY);
    write_message(&mut send, &welcome)
        .await
        .map_err(|_| EndReason::Failed)?;
    Ok(Entered {
        send,
        recv,
        rights,
        screens,
    })
}

/// The control stream of a device that was let in, and what it was told.
struct Entered {
    send: SendStream,
    recv: RecvStream,
    rights: Rights,
    screens: Vec<Screen>,
}

/// Which screens there are is for those who may see them.
async fn screens(shared: &Shared, rights: Rights) -> Vec<Screen> {
    if !rights.view {
        return Vec::new();
    }
    let backend = Arc::clone(&shared.backend);
    let screens = tokio::task::spawn_blocking(move || backend.screens()).await;
    screens.ok().and_then(Result::ok).unwrap_or_default()
}

/// What serves one session.
struct Host {
    shared: Arc<Shared>,
    session: Arc<Session>,
    control: mpsc::Sender<HostMessage>,
    video: Arc<VideoDesk>,
    video_thread: Worker,
    audio: Arc<Wanted<()>>,
    audio_thread: Worker,
    input: Arc<InputDesk>,
    input_thread: Worker,
    own_screen: Arc<Wanted<Option<ScreenShape>>>,
    own_screen_thread: Worker,
}

async fn serve(shared: &Arc<Shared>, session: &Arc<Session>, entered: Entered) -> EndReason {
    // Everything that writes here waits when the network does.
    let (control, messages) = mpsc::channel(64);
    let writer = tokio::spawn(streams::write_control(entered.send, messages, |message| {
        matches!(message, HostMessage::End(_))
    }));
    let host = Host::new(shared, session, control, entered.screens);
    crate::endpoint::allow_streams(
        &session.conn,
        ONE_WAY_STREAMS,
        crate::transfers::STREAMS + crate::folders::STREAMS + 1,
    );
    begin(shared, session);
    if shared.backend.makes_screens() {
        host.tell(HostMessage::OwnScreen(None)).await;
    }

    let reason = tokio::select! {
        biased;
        reason = session.over() => reason,
        reason = host.read_control(entered.recv) => reason,
        reason = host.follow_rights(entered.rights) => reason,
        reason = host.take_streams() => reason,
        reason = streams::two_way(shared, session) => reason,
        reason = sync::send(shared, session) => reason,
        reason = reach::tell(shared, &host.control, HostMessage::Reach) => reason,
        reason = let_go_in_silence(&session.conn, &host.input) => reason,
        reason = super::remember_later(shared, session) => reason,
    };
    session.end(reason);
    host.close(session.reason(), writer).await;
    reason
}

impl Host {
    fn new(
        shared: &Arc<Shared>,
        session: &Arc<Session>,
        control: mpsc::Sender<HostMessage>,
        screens: Vec<Screen>,
    ) -> Self {
        let line = Line {
            conn: session.conn.clone(),
            runtime: shared.runtime.clone(),
            clock: shared.clock,
            stop: session.stop.clone(),
        };
        let video = Arc::new(VideoDesk::new());
        let video_thread = VideoThread {
            session: session.id,
            device: session.device,
            looks: Arc::clone(&shared.looks),
            stop: session.stop.clone(),
            desk: Arc::clone(&video),
            backend: Arc::clone(&shared.backend),
            store: Arc::clone(&shared.store),
            rights: session.rights.subscribe(),
            control: control.clone(),
            line: line.clone(),
            screens,
            listed: std::time::Instant::now(),
            shape: None,
        };
        let audio = Arc::new(Wanted::new());
        let audio_thread = AudioThread {
            desk: Arc::clone(&audio),
            backend: Arc::clone(&shared.backend),
            rights: session.rights.subscribe(),
            control: control.clone(),
            line,
        };
        let input = Arc::new(InputDesk::new());
        let input_thread = InputThread {
            desk: Arc::clone(&input),
            backend: Arc::clone(&shared.backend),
            rights: session.rights.subscribe(),
            control: control.clone(),
            video: Arc::clone(&video),
        };
        let own_screen = Arc::new(Wanted::new());
        let own_screen_thread = ScreenThread {
            desk: Arc::clone(&own_screen),
            shared: Arc::clone(shared),
            session: Arc::clone(session),
            control: control.clone(),
        };
        Self {
            shared: Arc::clone(shared),
            session: Arc::clone(session),
            control,
            video,
            video_thread: Worker::new("farhand-video", move || video_thread.run()),
            audio,
            audio_thread: Worker::new("farhand-audio", move || audio_thread.run()),
            input,
            input_thread: Worker::new("farhand-input", move || input_thread.run()),
            own_screen,
            own_screen_thread: Worker::new("farhand-screen", move || own_screen_thread.run()),
        }
    }

    async fn read_control(&self, mut from: RecvStream) -> EndReason {
        loop {
            let message = match read_message(&mut from).await {
                Ok(message) => message,
                // The stream only ends with the connection, which then says
                // why.
                Err(FrameError::Io(_)) => {
                    let error = tokio::time::timeout(FAREWELL, self.session.conn.closed()).await;
                    return error.map_or(EndReason::Failed, |e| crate::wire::end_reason(&e));
                }
                Err(FrameError::TooLarge(_) | FrameError::Malformed(_)) => {
                    return EndReason::Failed;
                }
            };
            match message {
                ViewerMessage::Hello { .. } => return EndReason::Failed,
                // Each thread checks the right to see at the moment it acts.
                ViewerMessage::StartVideo(request) => {
                    self.video.start(request);
                    self.video_thread.start();
                }
                ViewerMessage::StopVideo => self.video.stop(),
                ViewerMessage::KeyFrame => self.video.key_frame(),
                ViewerMessage::Received { seq } => self.video.received(seq),
                ViewerMessage::StartAudio => {
                    self.audio.set(Some(()));
                    self.audio_thread.start();
                }
                ViewerMessage::StopAudio => self.audio.set(None),
                ViewerMessage::Ping { viewer_us } => {
                    self.tell(HostMessage::Pong {
                        viewer_us,
                        host_us: self.shared.clock.now(),
                    })
                    .await;
                }
                ViewerMessage::Bye => return EndReason::Closed,
                ViewerMessage::Reach(told) => {
                    reach::heard(&self.shared, self.session.device, told);
                }
                ViewerMessage::PointerApart(apart) => self.video.set_pointer_apart(apart),
                ViewerMessage::OwnScreen(shape) => {
                    self.own_screen.set(Some(shape));
                    self.own_screen_thread.start();
                }
                ViewerMessage::PickFiles => {
                    asks::pick_files(&self.shared, &self.session, &self.control).await;
                }
                ViewerMessage::Power(act) => {
                    asks::power(&self.shared, &self.session, &self.control, act).await;
                }
            }
        }
    }

    async fn tell(&self, message: HostMessage) {
        // The writer ends only with the connection.
        let _ = self.control.send(message).await;
    }

    /// Acts on a right that was taken at once, and tells the viewer.
    async fn follow_rights(&self, mut before: Rights) -> EndReason {
        let mut changes = self.session.rights.subscribe();
        if before.control {
            self.expect_input();
        }
        loop {
            let rights = match changes.wait_for(|rights| *rights != before).await {
                Ok(rights) => *rights,
                Err(_) => return EndReason::Failed,
            };
            if !rights.control {
                self.input.release();
            } else if !before.control {
                self.expect_input();
            }
            if !(rights.control && rights.view) {
                self.own_screen.set(Some(None));
            }
            self.video.wake();
            self.audio.poke();
            self.tell(HostMessage::Rights(rights)).await;
            if rights.view && !before.view {
                let screens = screens(&self.shared, rights).await;
                self.tell(HostMessage::Screens(screens)).await;
            }
            before = rights;
        }
    }

    fn expect_input(&self) {
        if self.shared.backend.opens_input_early() {
            self.input.ready();
            self.input_thread.start();
        }
    }

    async fn take_streams(&self) -> EndReason {
        loop {
            let (kind, stream) = match streams::next_one_way(&self.session).await {
                Ok(next) => next,
                Err(reason) => return reason,
            };
            match kind {
                StreamKind::Input => {
                    self.input_thread.start();
                    let desk = Arc::clone(&self.input);
                    let rights = self.session.rights.subscribe();
                    let control = self.control.clone();
                    tokio::spawn(read(stream, desk, rights, control));
                }
                StreamKind::Clipboard => {
                    streams::copy(&self.shared, &self.session, stream, false);
                }
                StreamKind::CopiedFiles => {
                    streams::copy(&self.shared, &self.session, stream, true);
                }
                StreamKind::Audio | StreamKind::Video | StreamKind::File | StreamKind::Folder => {
                    return EndReason::Failed;
                }
            }
        }
    }

    /// The screen, the sound and the input stop first. Then the viewer hears
    /// why, if it still can.
    async fn close(self, reason: EndReason, writer: JoinHandle<()>) {
        self.input.close();
        self.video.close();
        self.audio.close();
        self.own_screen.close();
        if self.session.conn.close_reason().is_none() {
            let told = async {
                self.tell(HostMessage::End(reason)).await;
                let _ = writer.await;
            };
            let _ = tokio::time::timeout(FAREWELL, told).await;
        }
        Close::End(reason).close(&self.session.conn);
        self.input_thread.ended().await;
        self.video_thread.ended().await;
        self.audio_thread.ended().await;
        self.own_screen_thread.ended().await;
    }
}
