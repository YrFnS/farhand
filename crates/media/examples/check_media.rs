//! Shows which encoders and decoders work on this PC and how long each takes
//! for a picture. Run it with `--release`; `-v` adds what FFmpeg says.
//!
//! ```sh
//! cargo run --release -p farhand-media --example check_media
//! ```

use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_media::{VideoDecoder, open_encoder_named, show_ffmpeg_log};
use farhand_platform::{
    CpuPixels, Decoder, Encoder, EncoderSetup, Frame, PixelFormat, Pixels, Plane, Result,
};
use farhand_proto::{Codec, ScreenId, VideoParams};

const NAMES: &[&str] = &[
    "hevc_nvenc",
    "h264_nvenc",
    "hevc_amf",
    "h264_amf",
    "hevc_qsv",
    "h264_qsv",
    "hevc_vaapi",
    "h264_vaapi",
    "libx264",
    "libx265",
];
const PICTURES: u32 = 120;

/// A desktop of sorts: lines of fine marks that scroll, and a slope of colour.
fn desktop(width: u32, height: u32, time: u32) -> Frame {
    let mut bytes = vec![0u8; (width * height * 4) as usize];
    for (y, row) in bytes.chunks_exact_mut(width as usize * 4).enumerate() {
        let y = y as u32;
        let line = (y + time * 3) / 18;
        for (x, pixel) in row.as_chunks_mut().0.iter_mut().enumerate() {
            let x = x as u32;
            let text = (y + time * 3) % 18 < 11 && x < width * 2 / 3;
            let mark = (x / 2 * 7919 + line * 104_729 + (y + time * 3) % 18 / 2 * 31) % 11 < 4;
            *pixel = if text && mark {
                [30, 30, 30, 0]
            } else if x < width * 2 / 3 {
                [250, 250, 250, 0]
            } else {
                [(x * 255 / width) as u8, (y * 255 / height) as u8, 90, 0]
            };
        }
    }
    Frame {
        captured: Instant::now(),
        width,
        height,
        pixels: Pixels::Cpu(CpuPixels {
            format: PixelFormat::Bgrx,
            planes: vec![Plane {
                offset: 0,
                stride: width as usize * 4,
            }],
            bytes: Arc::new(bytes),
        }),
    }
}

/// The fastest, the middle one and the slowest but one in twenty.
fn typical(mut times: Vec<Duration>) -> String {
    times.sort();
    let at = |part: usize| {
        times
            .get(times.len() * part / 100)
            .map_or(0.0, |t| t.as_secs_f64())
    };
    let [best, middle, slow] = [0, 50, 95].map(|part| at(part) * 1000.0);
    format!("{middle:.1} ms ({best:.1} to {slow:.1})")
}

fn measure(name: &str, frames: &[Frame]) -> Result<String> {
    let setup = EncoderSetup {
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: None,
        fps: 60,
        kbps: 30_000,
    };
    let start = Instant::now();
    let mut encoder = open_encoder_named(&setup, &frames[0], name)?;
    let opened = start.elapsed();
    let (width, height) = encoder.size();
    let mut decoder = VideoDecoder::new()?;
    decoder.configure(&VideoParams {
        screen: ScreenId(0),
        codec: encoder.codec(),
        width,
        height,
        fps: 60,
    })?;
    let (mut encoding, mut decoding, mut bytes, mut held) = (Vec::new(), Vec::new(), 0, 0);
    for i in 0..PICTURES {
        let start = Instant::now();
        let packet = encoder.encode(&frames[i as usize % frames.len()], false)?;
        encoding.push(start.elapsed());
        let Some(packet) = packet else {
            held += 1;
            continue;
        };
        bytes += packet.bytes.len();
        let start = Instant::now();
        held += u32::from(decoder.decode(&packet.bytes)?.is_none());
        decoding.push(start.elapsed());
    }
    let (encoding, decoding) = (typical(encoding), typical(decoding));
    let place = if decoder.on_graphics_card() {
        "card"
    } else {
        "processor"
    };
    let kbps = bytes * 60 * 8 / PICTURES as usize / 1000;
    Ok(format!(
        "encode {encoding}, decode on the {place} {decoding}, \
         {kbps} kbit/s, {held} held back, started in {} ms",
        opened.as_millis()
    ))
}

fn main() {
    if std::env::args().any(|arg| arg == "-v") {
        show_ffmpeg_log();
    }
    // What comes next is said before it starts. A PC that freezes then leaves
    // the step that it froze in.
    for (width, height) in [(1920, 1080), (2560, 1440)] {
        println!("{width}x{height}, from main memory");
        let frames: Vec<_> = (0..30).map(|time| desktop(width, height, time)).collect();
        for name in NAMES {
            println!("  now: {name}");
            std::thread::sleep(Duration::from_millis(200));
            match measure(name, &frames) {
                Ok(line) => println!("  {name:11} {line}"),
                Err(e) => println!("  {name:11} no: {e}"),
            }
        }
    }
}
