//! The pretend session: packets that say what to draw instead of encoded
//! pictures, at the pace and size that were asked for.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use farhand_core::{PairedDevice, Result, SessionId, Stats, ViewerEvents};
use farhand_proto::{
    AudioParams, Codec, DeviceInfo, EndReason, InputEvent, PacketHeader, Platform, PowerAct,
    Screen, ScreenId, VideoParams, VideoRequest,
};

use super::demo::Demo;
use super::demo_picture::Drawing;

enum Ask {
    Video(VideoRequest),
    Audio(bool),
    Dark(bool),
}

/// When each picture left, until it is on the screen, and how long the ones
/// of this second took.
#[derive(Default)]
struct Watch {
    left: Vec<(u64, Instant)>,
    took: Vec<u32>,
}

pub struct DemoViewer {
    id: SessionId,
    demo: Demo,
    asks: Sender<Ask>,
    pointer: Arc<Mutex<(f32, f32)>>,
    watch: Arc<Mutex<Watch>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn screens(platform: Platform) -> Vec<Screen> {
    let screen = |id, name: &str, width, height| Screen {
        id: ScreenId(id),
        name: name.into(),
        width,
        height,
        primary: id == 0,
    };
    match platform {
        Platform::Android => vec![screen(0, "Screen", 1080, 2340)],
        Platform::Windows | Platform::Linux => vec![
            screen(0, "Main screen, 2560 x 1440", 2560, 1440),
            screen(1, "Second screen, 1920 x 1080", 1920, 1080),
        ],
    }
}

struct Run {
    screens: Vec<Screen>,
    asks: Receiver<Ask>,
    pointer: Arc<Mutex<(f32, f32)>>,
    watch: Arc<Mutex<Watch>>,
    events: Arc<dyn ViewerEvents>,
}

impl DemoViewer {
    pub fn start(
        demo: Demo,
        id: SessionId,
        device: &PairedDevice,
        events: Arc<dyn ViewerEvents>,
    ) -> Self {
        let (send, asks) = channel();
        let pointer = Arc::new(Mutex::new((0.5, 0.5)));
        let watch = Arc::new(Mutex::new(Watch::default()));
        let run = Run {
            watch: Arc::clone(&watch),
            screens: screens(device.platform),
            asks,
            pointer: Arc::clone(&pointer),
            events,
        };
        let info = DeviceInfo {
            name: device.name.clone(),
            platform: device.platform,
            app_version: "demo".into(),
        };
        let rights = device.rights;
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            if std::env::var("FARHAND_DEMO").is_ok_and(|wants| wants.contains("refused")) {
                run.events.ended(EndReason::NotAllowed);
                return;
            }
            if std::env::var("FARHAND_DEMO").is_ok_and(|wants| wants.contains("broken")) {
                run.events.ended(EndReason::Failed);
                return;
            }
            run.events.welcome(&info, &rights, &run.screens);
            run.events.dark_screen(false);
            run.pictures();
            run.events.ended(EndReason::Closed);
        });
        Self {
            id,
            demo,
            asks: send,
            pointer,
            watch,
        }
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn start_video(&self, request: VideoRequest) -> Result<()> {
        let _ = self.asks.send(Ask::Video(request));
        Ok(())
    }

    pub fn request_key_frame(&self) {}

    pub fn shown(&self, seq: u64) {
        let mut watch = locked(&self.watch);
        let found = watch.left.iter().position(|(left, _)| *left == seq);
        if let Some(place) = found {
            let took = watch.left[place].1.elapsed().as_micros() as u32;
            watch.took.push(took);
            // Those before it were skipped.
            watch.left.drain(..=place);
        }
    }

    pub fn set_audio(&self, on: bool) {
        let _ = self.asks.send(Ask::Audio(on));
    }

    /// The cross in its picture isn't a pointer.
    pub fn set_pointer_apart(&self, _apart: bool) {}

    pub fn pick_files(&self) {}

    pub fn power(&self, _act: PowerAct) {}

    pub fn set_dark_screen(&self, on: bool) {
        let _ = self.asks.send(Ask::Dark(on));
    }

    pub fn input(&self, event: InputEvent) {
        if std::env::var_os("FARHAND_DEMO_INPUT").is_some() {
            eprintln!("{event:?}");
        }
        if let InputEvent::PointerTo { x, y, .. } = event {
            *locked(&self.pointer) = (x, y);
        }
    }

    pub fn end(&self) {
        self.demo.end(self.id);
    }
}

impl Drop for DemoViewer {
    fn drop(&mut self) {
        self.end();
    }
}

impl Run {
    fn params(&self, request: &VideoRequest) -> VideoParams {
        let screen = self
            .screens
            .iter()
            .find(|screen| screen.id == request.screen)
            .unwrap_or(&self.screens[0]);
        let (most_w, most_h) = request.fit.unwrap_or((screen.width, screen.height));
        let scale = (f64::from(most_w) / f64::from(screen.width))
            .min(f64::from(most_h) / f64::from(screen.height))
            .min(1.0);
        let size = |side: u32| (f64::from(side) * scale / 2.0) as u32 * 2;
        VideoParams {
            screen: screen.id,
            codec: Codec::H264,
            width: size(screen.width),
            height: size(screen.height),
            fps: request.max_fps,
        }
    }

    fn pictures(&self) {
        let start = Instant::now();
        let mut video: Option<VideoParams> = None;
        let mut sound = false;
        let mut seq = 0;
        let mut due = Instant::now();
        let mut said = Instant::now();
        loop {
            let wait = due.saturating_duration_since(Instant::now());
            match self.asks.recv_timeout(wait) {
                Ok(Ask::Video(request)) => {
                    let params = self.params(&request);
                    self.events.video(&params);
                    video = Some(params);
                    seq = 0;
                    continue;
                }
                Ok(Ask::Dark(on)) => self.events.dark_screen(on),
                Ok(Ask::Audio(on)) => {
                    sound = on;
                    if on {
                        self.events.audio(&AudioParams {
                            sample_rate: 48_000,
                            channels: 2,
                            packet_us: 10_000,
                        });
                    }
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
            let fps = video.map_or(60, |params| params.fps.max(1));
            due += Duration::from_secs(1) / u32::from(fps);
            let time = start.elapsed();
            if let Some(params) = video {
                let pointer = *locked(&self.pointer);
                let bytes = Drawing {
                    seconds: time.as_secs_f32(),
                    pointer,
                    size: (params.width, params.height),
                }
                .to_bytes();
                let us = time.as_micros() as u64;
                let header = PacketHeader {
                    seq,
                    key: seq == 0,
                    captured_us: us,
                    encoded_us: us,
                    sent_us: us,
                    len: bytes.len() as u32,
                };
                locked(&self.watch).left.push((seq, Instant::now()));
                seq += 1;
                self.events.picture(&header, &bytes);
            }
            if sound {
                for _ in 0..(100 / u32::from(fps)).max(1) {
                    self.events.audio_packet(&[]);
                }
            }
            if said.elapsed() > Duration::from_secs(1) {
                self.tell(said.elapsed().as_secs_f32());
                said = Instant::now();
            }
        }
    }

    /// The pace and the delay are measured. The rest is made up.
    fn tell(&self, seconds: f32) {
        let mut took = std::mem::take(&mut locked(&self.watch).took);
        took.sort_unstable();
        let at = |part: usize| took.get(took.len() * part / 20).copied().unwrap_or(0);
        let stats = Stats {
            fps: took.len() as f32 / seconds,
            kbps: 14_200,
            round_trip_us: 1900,
            encode_us: 3100,
            network_us: 1200,
            glass_us: at(10),
            glass_worst_us: at(19),
            relayed: false,
        };
        if std::env::var_os("FARHAND_DEMO_STATS").is_some() {
            eprintln!(
                "{:.1} shown a second, {} us from packet to screen, {} us at worst",
                stats.fps, stats.glass_us, stats.glass_worst_us
            );
        }
        self.events.stats(&stats);
    }
}
