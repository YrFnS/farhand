//! Sound to Opus and back. All of it is 48 kHz stereo.

use std::collections::VecDeque;
use std::os::raw::c_int;
use std::time::{Duration, Instant};

use farhand_platform::{
    AudioPacket, AudioSource, CHANNELS, Error, Result, SAMPLE_RATE, SoundCapture,
};
use farhand_proto::AudioParams;
use ffmpeg_sys_next as ff;

use crate::ff::{AvFrame, Context, Packet, check, quiet};

/// One moment of sound is one sample for each channel.
const STEREO: usize = CHANNELS as usize;
const PACKET: usize = SAMPLE_RATE as usize / 100;

/// Sounds as they are captured, encoded in packets of 10 ms.
pub struct OpusSource {
    capture: Box<dyn SoundCapture>,
    encoder: Context,
    packet: Packet,
    /// Moments in a packet.
    length: usize,
    /// Captured and not yet encoded, and when the first of it was captured.
    waiting: VecDeque<f32>,
    since: Instant,
    /// When each packet still in the encoder was captured.
    inside: VecDeque<Instant>,
    moments: i64,
}

impl OpusSource {
    pub fn new(capture: Box<dyn SoundCapture>, kbps: u32) -> Result<Self> {
        quiet();
        // FFmpeg's own encoder is a stand-in for builds without libopus: it
        // sounds worse, makes packets of 20 ms and keeps one or two back.
        let encoder = open_encoder(c"libopus", kbps).or_else(|_| open_encoder(c"opus", kbps))?;
        Self::with(capture, encoder)
    }

    pub(crate) fn with(capture: Box<dyn SoundCapture>, encoder: Context) -> Result<Self> {
        let length = usize::try_from(encoder.get().frame_size).unwrap_or(0);
        Ok(Self {
            capture,
            encoder,
            packet: Packet::new()?,
            length: if length == 0 { PACKET } else { length },
            waiting: VecDeque::new(),
            since: Instant::now(),
            inside: VecDeque::new(),
            moments: 0,
        })
    }

    /// Encodes the oldest sound that waits, with silence after it when it is
    /// less than a packet.
    fn encode(&mut self) -> Result<Option<AudioPacket>> {
        let planar = self.encoder.get().sample_fmt == ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP;
        let mut frame = AvFrame::new()?;
        let raw = frame.get_mut();
        raw.format = self.encoder.get().sample_fmt as c_int;
        raw.sample_rate = SAMPLE_RATE as c_int;
        raw.nb_samples = self.length as c_int;
        raw.pts = self.moments;
        // SAFETY: the frame is empty and says what it is to hold, so it gets
        // room for `length` moments: in `data[0]` alternating, or in the
        // first two of `data` when each channel is on its own.
        unsafe {
            ff::av_channel_layout_default(&mut raw.ch_layout, STEREO as c_int);
            check(ff::av_frame_get_buffer(raw, 0), "make room for sound")?;
            let (step, second) = if planar {
                (1, raw.data[1].cast::<f32>())
            } else {
                (STEREO, raw.data[0].cast::<f32>().add(1))
            };
            let first = raw.data[0].cast::<f32>();
            for i in 0..self.length {
                *first.add(i * step) = self.waiting.pop_front().unwrap_or(0.0);
                *second.add(i * step) = self.waiting.pop_front().unwrap_or(0.0);
            }
        }
        self.inside.push_back(self.since);
        self.since += duration(self.length);
        self.moments += self.length as i64;

        // SAFETY: the encoder is open; frame and packet are valid.
        let code = unsafe {
            check(
                ff::avcodec_send_frame(self.encoder.as_ptr(), frame.as_ptr()),
                "encode the sound",
            )?;
            ff::avcodec_receive_packet(self.encoder.as_ptr(), self.packet.as_ptr())
        };
        if code == ff::AVERROR(ff::EAGAIN) {
            return Ok(None);
        }
        check(code, "encode the sound")?;
        Ok(Some(AudioPacket {
            captured: self.inside.pop_front().unwrap_or(self.since),
            bytes: self.packet.bytes().to_vec(),
        }))
    }
}

impl AudioSource for OpusSource {
    fn params(&self) -> AudioParams {
        AudioParams {
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS,
            packet_us: duration(self.length).as_micros() as u32,
        }
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<AudioPacket>> {
        let end = Instant::now() + timeout;
        loop {
            while self.waiting.len() >= self.length * STEREO {
                if let Some(packet) = self.encode()? {
                    return Ok(Some(packet));
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            match self.capture.next(left)? {
                Some(sound) => {
                    // What still waits was captured right before this.
                    let before = duration(self.waiting.len() / STEREO);
                    self.since = sound.captured.checked_sub(before).unwrap_or(sound.captured);
                    let whole = sound.samples.len() / STEREO * STEREO;
                    self.waiting.extend(&sound.samples[..whole]);
                }
                // It went quiet. The last bit of sound goes out now, not
                // stuck to the start of the next.
                None if !self.waiting.is_empty() => {
                    if let Some(packet) = self.encode()? {
                        return Ok(Some(packet));
                    }
                }
                None => return Ok(None),
            }
        }
    }
}

/// Opus packets to samples: left, right, left, right.
pub struct OpusDecoder {
    decoder: Context,
    packet: Packet,
    last: Vec<f32>,
    missing: u32,
}

impl OpusDecoder {
    pub fn new() -> Result<Self> {
        quiet();
        // SAFETY: looks a number up.
        let found = unsafe { ff::avcodec_find_decoder(ff::AVCodecID::AV_CODEC_ID_OPUS) };
        if found.is_null() {
            return Err(Error::Unsupported(
                "this build of FFmpeg can't play Opus".into(),
            ));
        }
        let mut decoder = Context::new(found)?;
        let raw = decoder.get_mut();
        raw.sample_rate = SAMPLE_RATE as c_int;
        // SAFETY: fills in the layout of a context that is ours.
        unsafe { ff::av_channel_layout_default(&mut raw.ch_layout, STEREO as c_int) };
        decoder.open("start the sound decoder")?;
        Ok(Self {
            decoder,
            packet: Packet::new()?,
            last: vec![0.0; PACKET * STEREO],
            missing: 0,
        })
    }

    /// A packet that can't be decoded counts as a missing one.
    pub fn decode(&mut self, packet: &[u8]) -> Vec<f32> {
        match self.try_decode(packet) {
            Ok(samples) if !samples.is_empty() => {
                self.missing = 0;
                self.last.clone_from(&samples);
                samples
            }
            Ok(_) | Err(_) => self.conceal(),
        }
    }

    /// Something to play in place of a packet that never came: once the last
    /// sound backwards, which joins it without a click, fading out. Then
    /// silence.
    pub fn conceal(&mut self) -> Vec<f32> {
        self.missing += 1;
        if self.missing > 1 {
            return vec![0.0; self.last.len()];
        }
        let moments = self.last.len() / STEREO;
        let backwards = self.last.as_chunks::<STEREO>().0.iter().rev().enumerate();
        backwards
            .flat_map(|(i, moment)| {
                let volume = 1.0 - (i + 1) as f32 / moments as f32;
                moment.iter().map(move |sample| sample * volume)
            })
            .collect()
    }

    fn try_decode(&mut self, packet: &[u8]) -> Result<Vec<f32>> {
        if packet.is_empty() {
            // To FFmpeg that would be the end of all sound.
            return Ok(Vec::new());
        }
        self.packet.fill(packet)?;
        let frame = AvFrame::new()?;
        let mut samples = Vec::new();
        // SAFETY: the decoder is open; packet and frame are valid.
        unsafe {
            check(
                ff::avcodec_send_packet(self.decoder.as_ptr(), self.packet.as_ptr()),
                "decode the sound",
            )?;
            while ff::avcodec_receive_frame(self.decoder.as_ptr(), frame.as_ptr()) >= 0 {
                append(frame.get(), &mut samples)?;
            }
        }
        Ok(samples)
    }
}

/// # Safety
/// `frame` came from a decoder just now.
unsafe fn append(frame: &ff::AVFrame, samples: &mut Vec<f32>) -> Result<()> {
    let moments = usize::try_from(frame.nb_samples).unwrap_or(0);
    let stereo = frame.ch_layout.nb_channels == STEREO as c_int;
    let planar = frame.format == ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP as c_int;
    let packed = frame.format == ff::AVSampleFormat::AV_SAMPLE_FMT_FLT as c_int;
    if !stereo || !(planar || packed) {
        return Err(Error::Failed("the sound has an odd format".into()));
    }
    let first = frame.data[0].cast::<f32>();
    // SAFETY: a decoded frame holds `nb_samples` moments, in one plane or in
    // one for each channel, as its format says.
    unsafe {
        if packed {
            samples.extend_from_slice(std::slice::from_raw_parts(first, moments * STEREO));
        } else {
            let left = std::slice::from_raw_parts(first, moments);
            let right = std::slice::from_raw_parts(frame.data[1].cast::<f32>(), moments);
            samples.extend(left.iter().zip(right).flat_map(|(&l, &r)| [l, r]));
        }
    }
    Ok(())
}

pub(crate) fn open_encoder(name: &std::ffi::CStr, kbps: u32) -> Result<Context> {
    // SAFETY: `name` is a string.
    let found = unsafe { ff::avcodec_find_encoder_by_name(name.as_ptr()) };
    if found.is_null() {
        return Err(Error::Unsupported(
            "this build of FFmpeg can't encode Opus".into(),
        ));
    }
    let own = name == c"opus";
    let mut encoder = Context::new(found)?;
    let raw = encoder.get_mut();
    raw.sample_rate = SAMPLE_RATE as c_int;
    raw.sample_fmt = if own {
        ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP
    } else {
        ff::AVSampleFormat::AV_SAMPLE_FMT_FLT
    };
    raw.time_base = ff::AVRational {
        num: 1,
        den: SAMPLE_RATE as c_int,
    };
    raw.bit_rate = i64::from(kbps) * 1000;
    // SAFETY: fills in the layout of a context that is ours.
    unsafe { ff::av_channel_layout_default(&mut raw.ch_layout, STEREO as c_int) };
    if own {
        raw.strict_std_compliance = ff::FF_COMPLIANCE_EXPERIMENTAL;
        encoder.option("opus_delay", "10");
    } else {
        // Skips the part of Opus that waits for more sound.
        encoder.option("application", "lowdelay");
        encoder.option("frame_duration", "10");
    }
    encoder.open("start the sound encoder")?;
    Ok(encoder)
}

fn duration(moments: usize) -> Duration {
    Duration::from_nanos(moments as u64 * 1_000_000_000 / u64::from(SAMPLE_RATE))
}
