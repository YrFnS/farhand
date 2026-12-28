use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{
    AudioPacket, AudioSource, Clipboard, Copied, EncodedPicture, Error, HostBackend, InputSink,
    OnClipboard, Place, PointerShape, Result, VideoSource,
};
use farhand_proto::{
    AudioParams, ClipboardContent, Codec, InputEvent, PowerAct, Screen, ScreenId, ScreenShape,
    VideoParams, VideoRequest, WakeTarget,
};

use super::log::Log;
use crate::util::lock;

/// What happened to the made-up system.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Done {
    /// Told only of a system that opens it early.
    InputOpened,
    Input(InputEvent),
    /// A sink was dropped, and with it everything it held.
    Released,
    Key,
    Kbps(u32),
    Paused(bool),
    Pointer(bool),
    VideoOpened(VideoRequest),
    VideoClosed,
    AudioOpened,
    AudioClosed,
    ClipboardSet(ClipboardContent),
    FilesSet(Vec<PathBuf>),
    ScreenShaped(ScreenShape),
    ScreenRemoved,
    Power(PowerAct),
}

pub(super) struct FakeSystem {
    pub log: Arc<Log<Done>>,
    pub video: Arc<FakeVideo>,
    pub clipboard: Arc<FakeClipboard>,
    /// Input gets lost once, as when a desktop switches.
    pub lose_input: Arc<AtomicBool>,
    pub early_input: AtomicBool,
    pub wake: Mutex<Vec<WakeTarget>>,
    pub look: Mutex<Option<PointerShape>>,
    pub pointer_at: Mutex<Option<(i32, i32)>>,
    pub makes_screens: AtomicBool,
    pub places: Mutex<Vec<Place>>,
}

/// The knobs of the made-up camera.
pub(super) struct FakeVideo {
    pub width: AtomicU32,
    /// Screens beside the one that is shown.
    pub others: AtomicU32,
    pub bytes: AtomicU32,
    /// Pictures come this often when there is room, in microseconds.
    pub every_us: AtomicU64,
    /// Pictures handed over.
    pub made: AtomicU64,
    /// Only one can have its picture, and how many have it.
    pub once: AtomicBool,
    pub open: AtomicU32,
    /// It gets lost, and can't be opened while this is set.
    pub lost: AtomicBool,
    pub broken: AtomicBool,
}

impl FakeSystem {
    pub(super) fn new() -> Self {
        let log = Arc::new(Log::new());
        Self {
            clipboard: Arc::new(FakeClipboard {
                fails: AtomicU32::new(0),
                on_change: Mutex::new(None),
                log: Arc::clone(&log),
            }),
            video: Arc::new(FakeVideo {
                width: AtomicU32::new(1920),
                others: AtomicU32::new(0),
                bytes: AtomicU32::new(5_000),
                every_us: AtomicU64::new(2_000),
                made: AtomicU64::new(0),
                once: AtomicBool::new(false),
                open: AtomicU32::new(0),
                lost: AtomicBool::new(false),
                broken: AtomicBool::new(false),
            }),
            lose_input: Arc::new(AtomicBool::new(false)),
            early_input: AtomicBool::new(false),
            wake: Mutex::new(Vec::new()),
            look: Mutex::new(None),
            pointer_at: Mutex::new(None),
            makes_screens: AtomicBool::new(false),
            places: Mutex::new(Vec::new()),
            log,
        }
    }

    pub(super) fn inputs(&self) -> Vec<InputEvent> {
        self.log
            .all()
            .into_iter()
            .filter_map(|done| match done {
                Done::Input(event) => Some(event),
                _ => None,
            })
            .collect()
    }
}

impl HostBackend for FakeSystem {
    fn screens(&self) -> Result<Vec<Screen>> {
        let others = self.video.others.load(Ordering::Relaxed);
        let screen = |id| Screen {
            id: ScreenId(id),
            name: "made up".into(),
            width: self.video.width.load(Ordering::Relaxed),
            height: 1080,
            primary: id == 0,
        };
        Ok((0..=others).map(screen).collect())
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        if self.video.broken.load(Ordering::Relaxed) {
            return Err(Error::NotAllowed("Nobody agreed to it.".into()));
        }
        if self.video.lost.load(Ordering::Relaxed) {
            return Err(Error::Lost("The monitor is off.".into()));
        }
        if self.shows_a_screen_once() && self.video.open.load(Ordering::Relaxed) > 0 {
            return Err(Error::Lost("The parameter is incorrect.".into()));
        }
        self.video.open.fetch_add(1, Ordering::Relaxed);
        self.log.push(Done::VideoOpened(request.clone()));
        Ok(Box::new(FakeSource {
            video: Arc::clone(&self.video),
            log: Arc::clone(&self.log),
            key: true,
            width: self.video.width.load(Ordering::Relaxed),
        }))
    }

    fn shows_a_screen_once(&self) -> bool {
        self.video.once.load(Ordering::Relaxed)
    }

    fn makes_screens(&self) -> bool {
        self.makes_screens.load(Ordering::Relaxed)
    }

    /// It is the second one. One that is too narrow fails.
    fn shape_screen(&self, shape: &ScreenShape) -> Result<ScreenId> {
        self.log.push(Done::ScreenShaped(*shape));
        let narrow = shape.width == 320;
        let others = u32::from(!narrow);
        self.video.others.store(others, Ordering::Relaxed);
        if narrow {
            return Err(Error::Failed("It is too narrow.".into()));
        }
        Ok(ScreenId(1))
    }

    fn remove_screen(&self) {
        self.video.others.store(0, Ordering::Relaxed);
        self.log.push(Done::ScreenRemoved);
    }

    fn opens_input_early(&self) -> bool {
        self.early_input.load(Ordering::Relaxed)
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        if self.opens_input_early() {
            self.log.push(Done::InputOpened);
        }
        Ok(Box::new(FakeSink {
            log: Arc::clone(&self.log),
            lose: Arc::clone(&self.lose_input),
        }))
    }

    fn pointer_at(&self) -> Option<(i32, i32)> {
        *lock(&self.pointer_at)
    }

    fn pointer_shape(&self) -> Option<PointerShape> {
        lock(&self.look).clone()
    }

    fn open_audio(&self) -> Result<Box<dyn AudioSource>> {
        self.log.push(Done::AudioOpened);
        Ok(Box::new(FakeSound(Arc::clone(&self.log), 0)))
    }

    fn clipboard(&self) -> Option<Arc<dyn Clipboard>> {
        Some(Arc::clone(&self.clipboard) as Arc<dyn Clipboard>)
    }

    fn power(&self, act: PowerAct) -> Result<()> {
        self.log.push(Done::Power(act));
        match act {
            PowerAct::Sleep => Ok(()),
            PowerAct::Restart => Err(Error::NotAllowed("Someone else is signed in.".into())),
        }
    }

    fn places(&self) -> Result<Vec<Place>> {
        let places = lock(&self.places).clone();
        if places.is_empty() {
            return Err(Error::NotAllowed("Allow all files first.".into()));
        }
        Ok(places)
    }

    fn wake_targets(&self) -> Vec<WakeTarget> {
        lock(&self.wake).clone()
    }
}

struct FakeSource {
    video: Arc<FakeVideo>,
    log: Arc<Log<Done>>,
    key: bool,
    width: u32,
}

impl VideoSource for FakeSource {
    fn params(&self) -> VideoParams {
        VideoParams {
            screen: ScreenId(0),
            codec: Codec::H264,
            width: self.width,
            height: 1080,
            fps: 60,
        }
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<EncodedPicture>> {
        let every = Duration::from_micros(self.video.every_us.load(Ordering::Relaxed));
        if every > timeout {
            sleep(timeout);
            return Ok(None);
        }
        sleep(every);
        if self.video.lost.load(Ordering::Relaxed) {
            return Err(Error::Lost("The monitor is off.".into()));
        }
        let width = self.video.width.load(Ordering::Relaxed);
        if width != self.width {
            self.width = width;
            self.key = true;
        }
        let number = self.video.made.fetch_add(1, Ordering::Relaxed);
        let mut bytes = number.to_le_bytes().to_vec();
        bytes.resize(self.video.bytes.load(Ordering::Relaxed) as usize, 7);
        let now = Instant::now();
        Ok(Some(EncodedPicture {
            key: std::mem::take(&mut self.key),
            captured: now,
            encoded: now + Duration::from_micros(10),
            bytes,
        }))
    }

    fn request_key_frame(&mut self) {
        self.key = true;
        self.log.push(Done::Key);
    }

    fn set_bitrate(&mut self, kbps: u32) {
        self.log.push(Done::Kbps(kbps));
    }

    fn set_paused(&mut self, paused: bool) {
        self.log.push(Done::Paused(paused));
    }

    fn set_pointer(&mut self, shown: bool) {
        self.log.push(Done::Pointer(shown));
    }
}

impl Drop for FakeSource {
    fn drop(&mut self) {
        self.video.open.fetch_sub(1, Ordering::Relaxed);
        self.log.push(Done::VideoClosed);
    }
}

struct FakeSink {
    log: Arc<Log<Done>>,
    lose: Arc<AtomicBool>,
}

impl InputSink for FakeSink {
    fn send(&mut self, event: &InputEvent) -> Result<()> {
        if self.lose.swap(false, Ordering::Relaxed) {
            return Err(Error::Lost("Another desktop.".into()));
        }
        if *event == InputEvent::Text("fail".into()) {
            return Err(Error::Failed("It can't type that.".into()));
        }
        self.log.push(Done::Input(event.clone()));
        Ok(())
    }
}

impl Drop for FakeSink {
    fn drop(&mut self) {
        self.log.push(Done::Released);
    }
}

struct FakeSound(Arc<Log<Done>>, u8);

impl AudioSource for FakeSound {
    fn params(&self) -> AudioParams {
        AudioParams {
            sample_rate: 48_000,
            channels: 2,
            packet_us: 5_000,
        }
    }

    fn next(&mut self, _timeout: Duration) -> Result<Option<AudioPacket>> {
        sleep(Duration::from_millis(5));
        self.1 = self.1.wrapping_add(1);
        Ok(Some(AudioPacket {
            captured: Instant::now(),
            bytes: vec![self.1; 80],
        }))
    }
}

impl Drop for FakeSound {
    fn drop(&mut self) {
        self.0.push(Done::AudioClosed);
    }
}

pub(super) struct FakeClipboard {
    /// So many tries to listen for copies fail, as while a desktop starts.
    pub fails: AtomicU32,
    on_change: Mutex<Option<Arc<OnClipboard>>>,
    log: Arc<Log<Done>>,
}

impl FakeClipboard {
    /// The person at this device copies something.
    pub(super) fn copy(&self, content: ClipboardContent) {
        self.copied(Copied::Content(content));
    }

    pub(super) fn copied(&self, copied: Copied) {
        let on_change = lock(&self.on_change).clone();
        if let Some(on_change) = on_change {
            on_change(copied);
        }
    }

    pub(super) fn is_watched(&self) -> bool {
        lock(&self.on_change).is_some()
    }
}

impl Clipboard for FakeClipboard {
    fn watch(&self, on_change: OnClipboard) -> Result<()> {
        let left = self
            .fails
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            });
        if left.is_ok() {
            return Err(Error::Failed("It isn't there yet.".into()));
        }
        *lock(&self.on_change) = Some(Arc::new(on_change));
        Ok(())
    }

    fn set_files(&self, files: &[PathBuf]) -> Result<()> {
        self.log.push(Done::FilesSet(files.to_vec()));
        self.copied(Copied::Files(files.to_vec()));
        Ok(())
    }

    /// As real ones do, it reports this change as well.
    fn set(&self, content: &ClipboardContent) -> Result<()> {
        self.log.push(Done::ClipboardSet(content.clone()));
        self.copy(content.clone());
        Ok(())
    }
}
