//! The pretend session: packets that say what to draw instead of encoded
//! pictures, at the pace and size that were asked for.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use farhand_core::{PairedDevice, Result, SessionId, Stats, ViewerEvents};
use farhand_proto::{
    AudioParams, Codec, DeviceInfo, EndReason, InputEvent, PacketHeader, Platform, Screen,
    ScreenId, VideoParams, VideoRequest,
};

use super::demo::Demo;
use super::demo_picture::Drawing;

enum Ask {
    Video(VideoRequest),
    Audio(bool),
}

pub struct DemoViewer {
    id: SessionId,
    demo: Demo,
    asks: Sender<Ask>,
    pointer: Arc<Mutex<(f32, f32)>>,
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
        let run = Run {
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
            run.pictures();
            run.events.ended(EndReason::Closed);
        });
        Self {
            id,
            demo,
            asks: send,
            pointer,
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

    pub fn shown(&self, _seq: u64) {}

    pub fn set_audio(&self, on: bool) {
        let _ = self.asks.send(Ask::Audio(on));
    }

    pub fn input(&self, event: InputEvent) {
        if std::env::var_os("FARHAND_DEMO_INPUT").is_some() {
            eprintln!("{event:?}");
        }
        if let InputEvent::PointerTo { x, y, .. } = event {
            *self.pointer.lock().unwrap_or_else(PoisonError::into_inner) = (x, y);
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
                let pointer = *self.pointer.lock().unwrap_or_else(PoisonError::into_inner);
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
                seq += 1;
                self.events.picture(&header, &bytes);
            }
            if sound {
                for _ in 0..(100 / u32::from(fps)).max(1) {
                    self.events.audio_packet(&[]);
                }
            }
            if said.elapsed() > Duration::from_secs(1) {
                said = Instant::now();
                self.events.stats(&Stats {
                    fps: f32::from(fps),
                    kbps: 14_200,
                    round_trip_us: 1900,
                    encode_us: 3100,
                    network_us: 1200,
                    glass_us: 17_000,
                    glass_worst_us: 26_000,
                    relayed: false,
                });
            }
        }
    }
}
