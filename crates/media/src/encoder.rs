//! Captured pictures to H.264 or HEVC, on the best encoder that works.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use farhand_platform::{
    EncodedPicture, Encoder, EncoderSetup, Error, Frame, PixelFormat, Pixels, Result,
};
use farhand_proto::Codec;

use crate::choice::{Choice, NewRate, choices};
use crate::codec::OpenCodec;
use crate::convert::{Converter, cards};
use crate::ff::{AvFrame, quiet};
use crate::fit::fitted;

/// Some encoders give their first picture late. More than this is a queue.
const TRIAL_PICTURES: i64 = 3;
/// Where a new bitrate costs a key frame, which is rough while things move, it
/// has to be worth one. A lower one is needed soon, or the network chokes.
const LOWER_AFTER: Duration = Duration::from_secs(1);
const LOWER_BY: u32 = 10;
/// A higher one only looks better, and rises in many small steps. Percent.
const HIGHER_AFTER: Duration = Duration::from_secs(2);
const HIGHER_BY: u32 = 40;
/// Below this a picture can't be recognised.
const LEAST_KBPS: u32 = 200;

/// What a new encoder or a new conversion would be needed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    width: u32,
    height: u32,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cpu(PixelFormat),
    DmaBuf { fourcc: u32, modifier: u64 },
    Texture { device: usize, format: PixelFormat },
}

fn shape(frame: &Frame) -> Shape {
    Shape {
        width: frame.width,
        height: frame.height,
        kind: match &frame.pixels {
            Pixels::Cpu(pixels) => Kind::Cpu(pixels.format),
            Pixels::DmaBuf(buffer) => Kind::DmaBuf {
                fourcc: buffer.fourcc,
                modifier: buffer.modifier,
            },
            Pixels::Texture(texture) => Kind::Texture {
                device: texture.device as usize,
                format: texture.format,
            },
        },
    }
}

/// An encoder that has encoded a picture.
struct Running {
    choice: Choice,
    size: (u32, u32),
    kbps: u32,
    /// Since when it has this bitrate.
    since: Instant,
    converter: Converter,
    codec: OpenCodec,
    /// The last picture as the encoder took it, to encode it again.
    last: AvFrame,
}

pub struct VideoEncoder {
    setup: EncoderSetup,
    only: Option<String>,
    shape: Shape,
    running: Running,
    number: i64,
    /// When each picture that hasn't come out yet was captured.
    waiting: VecDeque<(i64, Instant)>,
    /// The encoder just started, so it owes a key frame.
    key_due: bool,
    failures: Vec<String>,
}

/// Opens the best encoder for pictures like `first`, by encoding it.
///
/// `Unsupported` for a picture on the graphics card can mean only that no
/// encoder reads it there. One in main memory may still work.
pub fn open_encoder(setup: &EncoderSetup, first: &Frame) -> Result<VideoEncoder> {
    VideoEncoder::open(setup, first, None)
}

/// As [`open_encoder`], but only the one FFmpeg calls `name`.
pub fn open_encoder_named(setup: &EncoderSetup, first: &Frame, name: &str) -> Result<VideoEncoder> {
    VideoEncoder::open(setup, first, Some(name.into()))
}

impl VideoEncoder {
    fn open(setup: &EncoderSetup, first: &Frame, only: Option<String>) -> Result<Self> {
        quiet();
        let mut setup = setup.clone();
        setup.kbps = setup.kbps.max(LEAST_KBPS);
        let mut failures = Vec::new();
        let running = start_best(&setup, first, only.as_deref(), &mut failures)?;
        Ok(Self {
            setup,
            only,
            shape: shape(first),
            running,
            number: 0,
            waiting: VecDeque::new(),
            key_due: true,
            failures,
        })
    }

    pub fn codec(&self) -> Codec {
        self.running.choice.codec
    }

    /// Of the encoded pictures.
    pub fn size(&self) -> (u32, u32) {
        self.running.size
    }

    /// What FFmpeg calls the encoder.
    pub fn name(&self) -> &'static str {
        self.running.choice.name
    }

    /// Whether its bitrate changes without a key frame.
    pub(crate) fn free_bitrate(&self) -> bool {
        self.running.choice.new_rate == NewRate::Free
    }

    /// What was tried before the encoder that works, and why it didn't.
    pub fn failures(&self) -> &[String] {
        &self.failures
    }

    /// Encodes the last picture once more, for a key frame or a sharper one.
    /// Before any was encoded, that is the one the encoder was opened with.
    pub fn encode_again(&mut self, key: bool) -> Result<Option<EncodedPicture>> {
        self.apply_bitrate(key)?;
        let picture = self.running.last.share()?;
        self.encode_converted(picture, Instant::now(), key)
    }

    fn try_encode(&mut self, frame: &Frame, key: bool) -> Result<Option<EncodedPicture>> {
        self.apply_bitrate(key)?;
        let picture = self.running.converter.convert(frame)?;
        self.encode_converted(picture, frame.captured, key)
    }

    fn encode_converted(
        &mut self,
        mut picture: AvFrame,
        captured: Instant,
        key: bool,
    ) -> Result<Option<EncodedPicture>> {
        self.running.last = picture.share()?;
        let key = key || self.key_due;
        let mut restarted = false;
        loop {
            self.number += 1;
            self.waiting.push_back((self.number, captured));
            let codec = &mut self.running.codec;
            let coded = codec.encode(&mut picture, self.number, key)?;
            self.key_due = false;
            let Some(coded) = coded else {
                return Ok(None);
            };
            let on_time = coded.number == self.number;
            if key && on_time && !coded.key && !restarted {
                // It can't make a key frame when asked, but its first is one.
                self.restart_codec()?;
                restarted = true;
                continue;
            }
            while self.waiting.front().is_some_and(|w| w.0 < coded.number) {
                self.waiting.pop_front();
            }
            let captured = self.waiting.pop_front().map_or(captured, |w| w.1);
            return Ok(Some(EncodedPicture {
                key: coded.key,
                captured,
                encoded: Instant::now(),
                bytes: coded.bytes,
            }));
        }
    }

    fn apply_bitrate(&mut self, key: bool) -> Result<()> {
        let running = &mut self.running;
        let (now, wanted) = (running.kbps, self.setup.kbps);
        let cost = running.choice.new_rate;
        // With a key frame that is due anyway it costs nothing more.
        if now == wanted
            || (cost != NewRate::Free
                && !key
                && !worth_a_key_frame(now, wanted, running.since.elapsed()))
        {
            return Ok(());
        }
        match cost {
            NewRate::Free | NewRate::KeyFrame => {
                running.codec.set_bitrate(wanted);
                running.kbps = wanted;
                running.since = Instant::now();
                Ok(())
            }
            NewRate::Restart => self.restart_codec(),
        }
    }

    /// The same encoder from the start, on the same kind of pictures.
    fn restart_codec(&mut self) -> Result<()> {
        let running = &mut self.running;
        running.codec = OpenCodec::open(
            &running.choice,
            &self.setup,
            running.size,
            running.converter.frames(),
        )?;
        running.kbps = self.setup.kbps;
        running.since = Instant::now();
        self.waiting.clear();
        self.key_due = true;
        Ok(())
    }

    /// Everything from the start: the picture has another size, or the
    /// encoder broke.
    fn restart(&mut self, frame: &Frame) -> Result<()> {
        self.waiting.clear();
        self.failures.clear();
        self.running = start_best(&self.setup, frame, self.only.as_deref(), &mut self.failures)?;
        self.shape = shape(frame);
        self.key_due = true;
        Ok(())
    }
}

impl Encoder for VideoEncoder {
    fn encode(&mut self, frame: &Frame, key: bool) -> Result<Option<EncodedPicture>> {
        if shape(frame) != self.shape {
            self.restart(frame)?;
        }
        match self.try_encode(frame, key) {
            Ok(picture) => Ok(picture),
            // A driver that restarted or a card that went away.
            Err(_) => {
                self.restart(frame)?;
                self.try_encode(frame, true)
            }
        }
    }

    fn set_bitrate(&mut self, kbps: u32) {
        self.setup.kbps = kbps.max(LEAST_KBPS);
    }
}

/// Whether a new bitrate is, after `since` with the old one.
fn worth_a_key_frame(now: u32, wanted: u32, since: Duration) -> bool {
    let (after, by) = if wanted < now {
        (LOWER_AFTER, LOWER_BY)
    } else {
        (HIGHER_AFTER, HIGHER_BY)
    };
    since >= after && u64::from(now.abs_diff(wanted)) * 100 >= u64::from(now) * u64::from(by)
}

fn start_best(
    setup: &EncoderSetup,
    frame: &Frame,
    only: Option<&str>,
    failures: &mut Vec<String>,
) -> Result<Running> {
    let size = fitted(frame.width, frame.height, setup.fit);
    for choice in choices(&setup.codecs, &frame.pixels, only) {
        for card in cards(choice.feed) {
            let started = Converter::open(choice.feed, card.as_ref(), frame, size)
                .and_then(|converter| start(&choice, setup, frame, size, converter));
            match started {
                Ok(running) => return Ok(running),
                Err(e) => {
                    let card = card.map(|c| format!(" on {}", c.to_string_lossy()));
                    failures.push(format!("{}{}: {e}", choice.name, card.unwrap_or_default()));
                }
            }
        }
    }
    let why = match failures.last() {
        Some(last) => format!("no video encoder works on this PC ({last})"),
        None => "this PC has no video encoder for this picture".into(),
    };
    Err(Error::Unsupported(why))
}

/// Encodes the picture to see that it works. A driver can accept every
/// setting and fail at the first picture.
fn start(
    choice: &Choice,
    setup: &EncoderSetup,
    frame: &Frame,
    size: (u32, u32),
    mut converter: Converter,
) -> Result<Running> {
    let mut codec = OpenCodec::open(choice, setup, size, converter.frames())?;
    let mut last = converter.convert(frame)?;
    // The real pictures count from 1.
    let mut on_time = false;
    for number in 1 - TRIAL_PICTURES..=0 {
        // The picture that went in must be the one that comes out.
        on_time = codec
            .encode(&mut last, number, true)?
            .is_some_and(|c| c.number == number);
        if on_time {
            break;
        }
    }
    if !on_time {
        return Err(Error::Failed("it keeps pictures back".into()));
    }
    Ok(Running {
        choice: *choice,
        size,
        kbps: setup.kbps,
        since: Instant::now(),
        converter,
        codec,
        last,
    })
}

#[cfg(test)]
#[path = "encoder_tests.rs"]
mod tests;
