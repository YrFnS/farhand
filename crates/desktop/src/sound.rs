//! Plays a host's sound a few hundredths of a second behind it, and never
//! further: what is late is dropped, not queued.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, SampleFormat, StreamConfig, SupportedBufferSize};
use farhand_platform::{CHANNELS, SAMPLE_RATE};

use crate::codec::{self, DecodeSound};
use crate::lang::tr;

const fn samples(milliseconds: usize) -> usize {
    SAMPLE_RATE as usize / 1000 * CHANNELS as usize * milliseconds
}

/// Playing starts with this much, enough for the network's usual unevenness.
const START: usize = samples(20);
/// With more than this waiting, the oldest is dropped down to `START`.
const MOST: usize = samples(50);
const ROOM: usize = samples(200);

/// One writer, one reader, no lock, so the sound card's thread never waits.
struct Ring {
    cells: Box<[AtomicU32]>,
    /// Both only grow. The difference is what waits.
    written: AtomicUsize,
    read: AtomicUsize,
}

impl Ring {
    fn new() -> Self {
        Self {
            cells: (0..ROOM).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    /// Leaves out what doesn't fit. The reader is far behind then and drops
    /// more than that.
    fn write(&self, samples: &[f32]) {
        let written = self.written.load(Ordering::Relaxed);
        let waiting = written - self.read.load(Ordering::Acquire);
        let room = (ROOM - waiting) & !1;
        let samples = &samples[..samples.len().min(room)];
        for (n, sample) in samples.iter().enumerate() {
            self.cells[(written + n) % ROOM].store(sample.to_bits(), Ordering::Relaxed);
        }
        self.written
            .store(written + samples.len(), Ordering::Release);
    }
}

/// The sound card's side.
struct Reader {
    ring: Arc<Ring>,
    /// Waiting for `START` before it plays again.
    filling: bool,
}

impl Reader {
    fn fill(&mut self, out: &mut [f32]) {
        let mut read = self.ring.read.load(Ordering::Relaxed);
        let mut waiting = self.ring.written.load(Ordering::Acquire) - read;
        // A card that takes more at once than usual needs more waiting.
        let start = START.max(out.len());
        if waiting > MOST.max(start * 2) {
            let late = (waiting - start) & !1;
            read += late;
            waiting -= late;
        }
        if self.filling && waiting < start {
            out.fill(0.0);
            self.ring.read.store(read, Ordering::Release);
            return;
        }
        let ready = waiting.min(out.len());
        self.filling = ready < out.len();
        for (n, sample) in out[..ready].iter_mut().enumerate() {
            let bits = self.ring.cells[(read + n) % ROOM].load(Ordering::Relaxed);
            *sample = f32::from_bits(bits);
        }
        out[ready..].fill(0.0);
        self.ring.read.store(read + ready, Ordering::Release);
    }
}

pub struct Player {
    decode: DecodeSound,
    decoded: Vec<f32>,
    ring: Arc<Ring>,
    // Plays until it is dropped.
    _stream: cpal::Stream,
}

impl Player {
    /// `on_trouble` is told once when the sound card goes away.
    pub fn open(on_trouble: impl Fn(String) + Send + 'static) -> Result<Self, String> {
        let decode = codec::sound().map_err(|error| error.to_string())?;
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| tr!("This PC has no sound output."))?;
        let config = StreamConfig {
            channels: CHANNELS.into(),
            sample_rate: SAMPLE_RATE,
            buffer_size: buffer(&device),
        };
        let ring = Arc::new(Ring::new());
        let mut reader = Reader {
            ring: Arc::clone(&ring),
            filling: true,
        };
        let failed = |error: cpal::Error| tr!("The sound can't be played: {why}", why = error);
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [f32], _| reader.fill(out),
                move |error| {
                    #[expect(
                        clippy::wildcard_enum_match_arm,
                        reason = "cpal may add kinds; all but these end the sound"
                    )]
                    match error.kind() {
                        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {}
                        _ => on_trouble(tr!("The sound stopped: {why}", why = error)),
                    }
                },
                None,
            )
            .map_err(failed)?;
        stream.play().map_err(failed)?;
        Ok(Self {
            decode,
            decoded: Vec::with_capacity(samples(60)),
            ring,
            _stream: stream,
        })
    }

    pub fn packet(&mut self, bytes: &[u8]) {
        self.decoded.clear();
        // A lost packet is a click, not a reason to stop.
        if (self.decode)(bytes, &mut self.decoded).is_ok() {
            self.ring.write(&self.decoded);
        }
    }
}

/// 10 ms at a time where the card can, its own choice elsewhere.
fn buffer(device: &cpal::Device) -> BufferSize {
    const WANTED: u32 = SAMPLE_RATE / 100;
    let ranges = device.supported_output_configs();
    let fits = ranges.into_iter().flatten().any(|range| {
        range.channels() == u16::from(CHANNELS)
            && range.sample_format() == SampleFormat::F32
            && match range.buffer_size() {
                SupportedBufferSize::Range { min, max } => (*min..=*max).contains(&WANTED),
                SupportedBufferSize::Unknown => false,
            }
    });
    if fits {
        BufferSize::Fixed(WANTED)
    } else {
        BufferSize::Default
    }
}

#[cfg(test)]
#[path = "sound_tests.rs"]
mod tests;
