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
/// So many times it goes as often as any picture. That is all it takes on a
/// good network.
const SMALL_REPEATS: u32 = 12;
/// On a slow one each of those is too small to make text readable, however
/// many there are. The same bytes in fewer pictures do, so the later ones are
/// this large, as a part of what the whole may take.
const LARGE_REPEATS: usize = 12;
/// But never so large that a new picture has to wait for longer than this.
const LARGEST: Duration = Duration::from_millis(134);
/// So many small pictures in a row had room for more and nothing left to say.
/// One alone can be the encoder's delay in following a new bitrate.
const DONE: u32 = 3;
/// NVIDIA's encoder goes quiet after a rough picture, with much left to say:
/// for 9 pictures at 1440p and 8 Mbit/s. So this is for all whose bitrate has
/// a price.
/// shortcut: at 1 Mbit/s it is quiet for longer, and 1440p stays rough. Count
/// what the key frame took too much if somebody has such a network.
const DONE_SLOWLY: u32 = 20;
/// To get sharp may take a byte for so many pixels.
const PIXELS_A_BYTE: usize = 2;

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
    pointer: bool,
    /// How many bytes may still go into sending the last picture again.
    to_sharpen: usize,
    /// How often it has been sent again. More than never means that the screen
    /// rests.
    repeats: u32,
    /// How many small ones came last.
    small: u32,
    /// For how many pictures' time the next one counts.
    grown: u32,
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
            pointer: true,
            to_sharpen: 0,
            repeats: 0,
            small: 0,
            grown: 1,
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
        self.capture.set_pointer(self.pointer);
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
        self.sent_at = Instant::now();
        self.repeats = if fresh { 0 } else { self.repeats + 1 };
        let free = self.encoder.free_bitrate();
        let small = picture.bytes.len() < self.share() * self.grown as usize / 4;
        self.small = if small && !fresh { self.small + 1 } else { 0 };
        self.to_sharpen = if fresh {
            self.most_to_sharpen()
        } else if self.small >= if free { DONE } else { DONE_SLOWLY } {
            0
        } else {
            self.to_sharpen.saturating_sub(picture.bytes.len())
        };
        // Larger ones need another bitrate, and a key frame for it would be as
        // rough as the first.
        self.grow(if self.repeats < SMALL_REPEATS || !free {
            1
        } else {
            self.large()
        });
        Some(picture)
    }

    /// The bytes that each picture gets.
    fn share(&self) -> usize {
        self.kbps as usize * 1000 / 8 / usize::from(self.fps)
    }

    fn most_to_sharpen(&self) -> usize {
        self.params.width as usize * self.params.height as usize / PIXELS_A_BYTE
    }

    /// For how many pictures' time a large repeat counts.
    fn large(&self) -> u32 {
        let wanted = self.most_to_sharpen() / LARGE_REPEATS / self.share().max(1);
        let most = LARGEST.as_millis() * u128::from(self.fps) / 1000;
        u32::try_from(most.min(wanted as u128)).map_or(1, |grown| grown.max(1))
    }

    /// Makes the next pictures so much larger. As they come that much later,
    /// the bitrate stays what it is.
    fn grow(&mut self, grown: u32) {
        self.grown = grown;
        self.encoder.set_bitrate(self.kbps.saturating_mul(grown));
    }

    /// When the last picture is to be sent again if no new one comes.
    fn again_at(&self) -> Option<Instant> {
        if self.key_wanted {
            return Some(self.sent_at);
        }
        let pictures = match (self.to_sharpen, self.repeats) {
            (0, _) => return None,
            (_, 0) => REST,
            _ => self.grown,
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
                    self.grow(1);
                    let picture = self.encode(frame)?;
                    self.sent(picture, true)
                }
                None if again.is_some_and(|at| at <= Instant::now()) => {
                    if self.key_wanted {
                        self.grow(1);
                    }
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
        self.grow(self.grown);
    }

    fn set_pointer(&mut self, shown: bool) {
        self.pointer = shown;
        self.capture.set_pointer(shown);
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

    fn set_pointer(&mut self, _shown: bool) {}
}
