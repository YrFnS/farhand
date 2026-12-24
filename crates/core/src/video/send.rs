//! The host's video thread. It holds the source, and takes a picture only
//! when the viewer is ready for one.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use farhand_platform::{Error, HostBackend, VideoSource};
use farhand_proto::{DeviceId, HostMessage, Rights, Screen, ScreenId, VideoParams, VideoRequest};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::desk::VideoDesk;
use super::looks::{self, Look, Looks};
use super::pointer::Pointer;
use super::rate::RateControl;
use super::stream::VideoOut;
use super::{MAX_PICTURE, known};
use crate::endpoint::route;
use crate::line::{Line, SendFailed};
use crate::store::Store;
use crate::util::lock;
use crate::{SessionId, Settings};

/// How long the source may wait for something to change. After that the
/// thread looks whether anyone still wants it.
const LOOK_UP: Duration = Duration::from_millis(50);
/// No answer for this long, on a network that should have brought one.
const STALL: Duration = Duration::from_millis(500);
const LONGEST_STALL: Duration = Duration::from_secs(4);
/// A decoder that lost its place asks until it gets a key frame. One in this
/// time is enough.
const KEY_FRAME_EVERY: Duration = Duration::from_millis(250);
/// A screen that is gone for less than this isn't worth a word.
const TELL_AFTER: Duration = Duration::from_secs(2);

/// How often to look for a monitor that was plugged in, while nothing on the
/// screen moves and nobody waits for a picture.
const NEW_SCREENS: Duration = Duration::from_secs(2);

const NOT_ALLOWED: &str = "The other device doesn't let this one see its screen.";

pub(crate) struct VideoThread {
    pub session: SessionId,
    pub device: DeviceId,
    pub looks: Arc<Looks>,
    /// The session has ended.
    pub stop: CancellationToken,
    pub desk: Arc<VideoDesk>,
    pub backend: Arc<dyn HostBackend>,
    pub store: Arc<Store>,
    pub rights: watch::Receiver<Rights>,
    pub control: mpsc::Sender<HostMessage>,
    /// It stops when the session does, or this look at the screen.
    pub line: Line,
    /// The screens as the viewer knows them.
    pub screens: Vec<Screen>,
    /// When that list was made.
    pub listed: Instant,
    /// The shape of the last picture.
    pub shape: Option<VideoParams>,
}

/// Why a source is no longer read.
enum Over {
    /// Something else is wanted now, or nothing.
    Changed,
    Ended,
    Lost(String),
    Failed(String),
}

impl VideoThread {
    pub(crate) fn run(mut self) {
        let settings = self.store.settings();
        let first = known::first(&self.line, &self.store, self.device);
        let limits = (settings.min_kbps, settings.max_kbps);
        let mut rate = RateControl::new(limits, first, Instant::now());
        while let Some((request, version)) = self.desk.wanted.next() {
            let goes_on = self.serve(&request, version, &mut rate);
            self.looks.end(self.session);
            if !goes_on {
                break;
            }
        }
        known::remember(&self.line, &self.store, self.device, &rate);
    }

    /// Opens the source again for as long as it only gets lost. Returns
    /// false when the session has ended.
    fn serve(&mut self, request: &VideoRequest, version: u64, rate: &mut RateControl) -> bool {
        let mut lost_since: Option<Instant> = None;
        let mut told = false;
        let mut pause = Duration::from_millis(50);
        loop {
            let settings = self.store.settings();
            let request = within(request, &settings);
            rate.set_limits(settings.min_kbps, request.max_kbps);
            rate.set_pace(request.max_fps);
            let over = if !self.rights.borrow().view {
                Over::Failed(String::from(NOT_ALLOWED))
            } else if !self.may_look(request.screen) {
                Over::Lost(String::from(looks::TAKEN))
            } else {
                match self.backend.open_video(&request) {
                    Ok(mut source) => {
                        let mut first = || {
                            lost_since = None;
                            told = false;
                            pause = Duration::from_millis(50);
                        };
                        self.stream(source.as_mut(), version, rate, &mut first)
                    }
                    Err(Error::Lost(reason)) => Over::Lost(reason),
                    Err(error) => Over::Failed(error.to_string()),
                }
            };
            let reason = match over {
                Over::Changed => return true,
                Over::Ended => {
                    // Or only this look, for another of the same device.
                    return self.line.stop.is_cancelled() && !self.stop.is_cancelled();
                }
                Over::Failed(reason) => {
                    self.desk.wanted.clear(version);
                    return self.stopped(&request, reason);
                }
                Over::Lost(reason) => reason,
            };
            // The one that was asked for may be gone for good, or have come
            // back as another. A monitor that was pulled out leaves others.
            self.tell_screens();
            let since = *lost_since.get_or_insert_with(Instant::now);
            if !told && since.elapsed() > TELL_AFTER {
                told = true;
                if !self.stopped(&request, reason) {
                    return false;
                }
            }
            let pokes = self.desk.wanted.pokes();
            if !self.desk.wanted.is_current(version) {
                return true;
            }
            self.desk.wanted.wait(pokes, pause);
            pause = (pause * 2).min(Duration::from_secs(1));
        }
    }

    /// Whether the system can show the screen to this session too.
    fn may_look(&mut self, screen: ScreenId) -> bool {
        if !self.backend.shows_a_screen_once() {
            return true;
        }
        self.line.stop = self.stop.child_token();
        self.looks.begin(Look {
            session: self.session,
            device: self.device,
            screen,
            desk: Arc::clone(&self.desk),
            control: self.control.clone(),
            over: self.line.stop.clone(),
        })
    }

    fn stopped(&self, request: &VideoRequest, reason: String) -> bool {
        self.tell(HostMessage::VideoStopped {
            screen: request.screen,
            reason,
        })
    }

    fn tell(&self, message: HostMessage) -> bool {
        self.control.blocking_send(message).is_ok()
    }

    fn stream(
        &mut self,
        source: &mut dyn VideoSource,
        version: u64,
        rate: &mut RateControl,
        first: &mut dyn FnMut(),
    ) -> Over {
        let mut out = None;
        let over = self.pictures(source, version, rate, first, &mut out);
        if let Some(out) = out {
            // Nobody is to see what was taken before the right was, or
            // before the request changed.
            out.drop_all();
        }
        over
    }

    fn pictures(
        &mut self,
        source: &mut dyn VideoSource,
        version: u64,
        rate: &mut RateControl,
        first: &mut dyn FnMut(),
        out: &mut Option<VideoOut>,
    ) -> Over {
        let mut paused = false;
        let mut kbps = 0;
        let mut patience = STALL;
        let mut last_key = None;
        let mut pointer = Pointer::default();
        rate.restart(Instant::now());
        self.restart_flow();
        source.request_key_frame();
        loop {
            let pokes = self.desk.wanted.pokes();
            if !self.desk.wanted.is_current(version) {
                return Over::Changed;
            }
            if !self.rights.borrow().view {
                return Over::Failed(String::from(NOT_ALLOWED));
            }
            let apart = self.desk.pointer_apart.load(Ordering::Relaxed);
            if let Some(look) = pointer.follow(apart, source, self.backend.as_ref())
                && !self.tell(HostMessage::Pointer(look))
            {
                return Over::Ended;
            }
            let now = Instant::now();
            if self.follow(rate) {
                patience = STALL;
            }
            rate.step(now);
            if rate.kbps() != kbps {
                kbps = rate.kbps();
                source.set_bitrate(kbps);
            }

            let (room, waiting) = self.look(rate, patience);
            if waiting.is_zero() {
                rate.stalled(now);
                patience = (patience * 2).min(LONGEST_STALL);
                if let Some(out) = out.take() {
                    out.drop_all();
                }
                self.restart_flow();
                source.request_key_frame();
                continue;
            }
            if !room {
                if !paused {
                    paused = true;
                    source.set_paused(true);
                }
                self.desk.wanted.wait(pokes, waiting.min(LOOK_UP));
                continue;
            }
            if paused {
                paused = false;
                source.set_paused(false);
            }
            if last_key.is_none_or(|last: Instant| last.elapsed() > KEY_FRAME_EVERY)
                && self.desk.key.swap(false, Ordering::Relaxed)
            {
                last_key = Some(now);
                source.request_key_frame();
            }

            let picture = match source.next(waiting.min(LOOK_UP)) {
                Ok(Some(picture)) => picture,
                Ok(None) => {
                    if self.listed.elapsed() > NEW_SCREENS {
                        self.tell_screens();
                    }
                    continue;
                }
                Err(Error::Lost(reason)) => return Over::Lost(reason),
                Err(error) => return Over::Failed(error.to_string()),
            };
            if picture.bytes.len() > MAX_PICTURE {
                return Over::Failed(String::from(
                    "The encoder made a picture that is too large to send. Ask for a smaller one.",
                ));
            }
            // What was allowed when the source was asked may not be now.
            if !self.rights.borrow().view {
                return Over::Failed(String::from(NOT_ALLOWED));
            }

            let params = source.params();
            if let Some(old) = out.take_if(|out| out.params != params) {
                old.finish();
            }
            if out.is_none() && !picture.key {
                // It was encoded before the key frame was asked for, and
                // nobody could decode it at the start of a stream.
                continue;
            }
            let bytes = picture.bytes.len();
            let time = patience + transfer_time(bytes, rate) * 2;
            let sent = self.open(out, params, patience).and_then(|out| {
                // The answer can be here before the call below returns.
                let sent = (out.next(), bytes, Instant::now());
                lock(&self.desk.flow).flow.sent(sent.0, sent.1, sent.2);
                out.send(&self.line, picture, time)
            });
            match sent {
                Ok(()) => first(),
                Err(SendFailed::Ended) => return Over::Ended,
                Err(SendFailed::Stalled) => {
                    rate.stalled(Instant::now());
                    if let Some(out) = out.take() {
                        out.drop_all();
                    }
                    self.restart_flow();
                    source.request_key_frame();
                }
            }
        }
    }

    /// The stream for pictures of this shape. A new one is told of on the
    /// control stream too.
    fn open<'a>(
        &mut self,
        out: &'a mut Option<VideoOut>,
        params: VideoParams,
        time: Duration,
    ) -> Result<&'a mut VideoOut, SendFailed> {
        if out.is_none() {
            if !self.tell(HostMessage::Video(params)) {
                return Err(SendFailed::Ended);
            }
            if self
                .shape
                .replace(params)
                .is_some_and(|last| last != params)
            {
                self.tell_screens();
            }
            self.restart_flow();
        }
        match out {
            Some(out) => Ok(out),
            None => Ok(out.insert(VideoOut::open(&self.line, params, time)?)),
        }
    }

    /// Tells of the screens when they aren't those the viewer knows. The
    /// picture's shape changes when a phone turns or a monitor changes, and
    /// then the list did too.
    fn tell_screens(&mut self) {
        self.listed = Instant::now();
        if let Ok(screens) = self.backend.screens()
            && screens != self.screens
        {
            self.screens.clone_from(&screens);
            self.tell(HostMessage::Screens(screens));
        }
    }

    fn restart_flow(&self) {
        let mut answers = lock(&self.desk.flow);
        answers.flow.restart(Instant::now());
        answers.new.clear();
    }

    /// Feeds what arrived into the rate. Returns whether anything did.
    fn follow(&self, rate: &mut RateControl) -> bool {
        let new = std::mem::take(&mut lock(&self.desk.flow).new);
        if new.is_empty() {
            return false;
        }
        let round_trip = route(&self.line.conn).map_or(Duration::ZERO, |way| way.round_trip);
        for answer in new {
            rate.answered(answer, round_trip);
        }
        true
    }

    /// Whether there is room for a picture, and how much longer to wait for
    /// an answer before calling it a stall.
    fn look(&self, rate: &RateControl, patience: Duration) -> (bool, Duration) {
        let window = rate.window(self.store.settings().frames_in_flight);
        let answers = lock(&self.desk.flow);
        let bytes = answers.flow.unanswered_bytes();
        if bytes == 0 {
            return (answers.flow.has_room(window), LONGEST_STALL);
        }
        let silence = answers.flow.silence(Instant::now());
        let room = answers.flow.has_room(window);
        drop(answers);
        // A key frame on a slow line takes its time, and that is no stall.
        // Neither is a long way.
        let round_trip = route(&self.line.conn).map_or(Duration::ZERO, |way| way.round_trip);
        let allowed = patience + transfer_time(bytes, rate) * 2 + round_trip * 3;
        (room, allowed.saturating_sub(silence))
    }
}

/// How long so many bytes take at the rate that the network is thought to
/// carry.
fn transfer_time(bytes: usize, rate: &RateControl) -> Duration {
    let bits = u64::try_from(bytes).unwrap_or(u64::MAX).saturating_mul(8);
    Duration::from_millis(bits / u64::from(rate.kbps().max(1)))
}

/// What the viewer asks for, as far as this device's owner lets it.
fn within(request: &VideoRequest, settings: &Settings) -> VideoRequest {
    // Each once: trying an encoder takes a while, and a message has room for
    // tens of thousands.
    let mut codecs = Vec::new();
    for codec in &request.codecs {
        if !codecs.contains(codec) {
            codecs.push(*codec);
        }
    }
    VideoRequest {
        screen: request.screen,
        codecs,
        fit: request
            .fit
            .map(|(width, height)| (width.max(16), height.max(16))),
        max_fps: request.max_fps.clamp(1, settings.max_fps),
        max_kbps: request.max_kbps.clamp(settings.min_kbps, settings.max_kbps),
    }
}

#[cfg(test)]
#[path = "send_tests.rs"]
mod tests;
