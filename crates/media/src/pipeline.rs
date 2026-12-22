//! A PC's screen as encoded pictures: a capture and an encoder joined.

use std::time::{Duration, Instant};

use farhand_platform::{
    EncodedPicture, Encoder, EncoderSetup, Error, Frame, Pixels, Result, ScreenCapture, VideoSource,
};
use farhand_proto::{ScreenId, VideoParams, VideoRequest};

use crate::encoder::{VideoEncoder, open_encoder};

/// Where a capture may leave its pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Wherever they are, best on the graphics card.
    Any,
    /// In main memory, because no encoder reads them on the graphics card.
    Main,
}

/// Starts a capture, and starts it anew when the first kind of memory turns
/// out to be of no use.
pub type OpenCapture = Box<dyn FnMut(Memory) -> Result<Box<dyn ScreenCapture>>>;

/// How long the first picture of a capture may take.
const FIRST_PICTURE: Duration = Duration::from_secs(3);
/// Each picture gets the same share of the bitrate, so one with much news is
/// rough. A screen that then rests is sent again until it is sharp. It rests
/// when nothing came for so many pictures' time, which a film never reaches.
const REST: u32 = 3;
/// How often it is sent again at most.
const MOST_REPEATS: u32 = 12;

pub struct PipelineSource {
    screen: ScreenId,
    fps: u16,
    kbps: u32,
    open: OpenCapture,
    memory: Memory,
    capture: Box<dyn ScreenCapture>,
    encoder: VideoEncoder,
    params: VideoParams,
    key_wanted: bool,
    /// How often the last picture may still be sent again.
    repeats: u32,
    /// It has been sent again already, so the screen rests.
    resting: bool,
    sent_at: Instant,
}

impl PipelineSource {
    pub fn new(request: &VideoRequest, mut open: OpenCapture) -> Result<Self> {
        let setup = EncoderSetup {
            codecs: request.codecs.clone(),
            fit: request.fit,
            fps: request.max_fps.max(1),
            kbps: request.max_kbps,
        };
        let mut memory = Memory::Any;
        let mut capture = open(memory)?;
        let first = first_picture(capture.as_mut())?;
        let encoder = match open_encoder(&setup, &first) {
            Err(_) if on_card(&first) => {
                memory = Memory::Main;
                // Some systems allow only one capture of a screen.
                drop(first);
                drop(capture);
                capture = open(memory)?;
                let first = first_picture(capture.as_mut())?;
                open_encoder(&setup, &first)?
            }
            other => other?,
        };
        Ok(Self {
            screen: request.screen,
            fps: setup.fps,
            kbps: setup.kbps,
            open,
            memory,
            capture,
            params: params(request.screen, setup.fps, &encoder),
            encoder,
            key_wanted: true,
            repeats: 0,
            resting: false,
            sent_at: Instant::now(),
        })
    }

    /// The encoder at work, and what kept better ones from it.
    pub fn encoder(&self) -> &VideoEncoder {
        &self.encoder
    }

    fn encode(&mut self, frame: Frame) -> Result<Option<EncodedPicture>> {
        let key = self.key_wanted;
        match self.encoder.encode(&frame, key) {
            // Everything made on that card is useless now, the capture too.
            #[cfg(windows)]
            Err(_) if crate::d3d11::is_gone(&frame) => {
                Err(Error::Lost("the graphics card's driver restarted".into()))
            }
            // Only the first picture was tried. A later one can be of a kind
            // that the encoder can't read, on another card for instance.
            Err(_) if self.memory == Memory::Any && on_card(&frame) => {
                drop(frame);
                self.fall_back()
            }
            other => other,
        }
    }

    fn fall_back(&mut self) -> Result<Option<EncodedPicture>> {
        self.memory = Memory::Main;
        // The old capture ends before the new one starts.
        self.capture = Box::new(Gone);
        self.capture = (self.open)(Memory::Main)?;
        let frame = first_picture(self.capture.as_mut())?;
        self.encoder.encode(&frame, true)
    }

    /// Keeps the books for a picture that goes out.
    fn sent(&mut self, picture: Option<EncodedPicture>, fresh: bool) -> Option<EncodedPicture> {
        let picture = picture?;
        // A key frame is as rough as a picture never seen before.
        let fresh = fresh || picture.key;
        self.params = params(self.screen, self.fps, &self.encoder);
        self.key_wanted &= !picture.key;
        let share = self.kbps as usize * 1000 / 8 / usize::from(self.fps);
        self.resting = !fresh;
        self.sent_at = Instant::now();
        self.repeats = if fresh {
            MOST_REPEATS
        } else if picture.bytes.len() < share / 4 {
            // There was room for more and nothing left to say.
            0
        } else {
            self.repeats.saturating_sub(1)
        };
        Some(picture)
    }

    /// When the last picture is to be sent again if no new one comes.
    fn again_at(&self) -> Option<Instant> {
        if self.key_wanted {
            return Some(self.sent_at);
        }
        let pictures = match (self.repeats, self.resting) {
            (0, _) => return None,
            (_, true) => 1,
            (_, false) => REST,
        };
        Some(self.sent_at + Duration::from_secs(1) * pictures / u32::from(self.fps))
    }
}

impl VideoSource for PipelineSource {
    fn params(&self) -> VideoParams {
        self.params
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<EncodedPicture>> {
        let end = Instant::now() + timeout;
        loop {
            let again = self.again_at();
            let until = again.map_or(end, |at| at.min(end));
            let wait = until.saturating_duration_since(Instant::now());
            let picture = match self.capture.next_frame(wait)? {
                Some(frame) => {
                    let picture = self.encode(frame)?;
                    self.sent(picture, true)
                }
                None if again.is_some_and(|at| at <= Instant::now()) => {
                    let picture = self.encoder.encode_again(self.key_wanted)?;
                    self.sent(picture, false)
                }
                None => None,
            };
            if picture.is_some() || Instant::now() >= end {
                return Ok(picture);
            }
        }
    }

    fn request_key_frame(&mut self) {
        self.key_wanted = true;
    }

    fn set_bitrate(&mut self, kbps: u32) {
        self.kbps = kbps;
        self.encoder.set_bitrate(kbps);
    }
}

fn params(screen: ScreenId, fps: u16, encoder: &VideoEncoder) -> VideoParams {
    let (width, height) = encoder.size();
    VideoParams {
        screen,
        codec: encoder.codec(),
        width,
        height,
        fps,
    }
}

fn on_card(frame: &Frame) -> bool {
    match frame.pixels {
        Pixels::Cpu(_) => false,
        Pixels::DmaBuf(_) | Pixels::Texture(_) => true,
    }
}

fn first_picture(capture: &mut dyn ScreenCapture) -> Result<Frame> {
    capture
        .next_frame(FIRST_PICTURE)?
        .ok_or_else(|| Error::Lost("the screen gives no picture".into()))
}

/// Stands in while one capture ends and the next starts.
struct Gone;

impl ScreenCapture for Gone {
    fn size(&self) -> (u32, u32) {
        (0, 0)
    }

    fn next_frame(&mut self, _timeout: Duration) -> Result<Option<Frame>> {
        Err(Error::Lost("the screen's capture has ended".into()))
    }
}
