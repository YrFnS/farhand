//! What this PC does when someone looks at it: how its pictures get to the
//! encoder, which encoder that is, and how long each step takes. It moves the
//! mouse pointer a little all the while, so that there is news to send.
//!
//! ```sh
//! cargo run --release -p farhand-desktop --example check_screen
//! ```

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;
use std::time::{Duration, Instant};

use farhand_media::{Memory, OpusSource, PipelineSource, VideoDecoder, show_ffmpeg_log};
use farhand_platform::{
    AudioSource, CaptureOptions, Decoder, Frame, InputSink, Pixels, Result, ScreenCapture,
    VideoSource,
};
use farhand_proto::{Codec, InputEvent, Screen, VideoRequest};

type Whatever<T> = std::result::Result<T, Box<dyn Error>>;

const FPS: u16 = 60;
const MEASURE: Duration = Duration::from_secs(4);

#[cfg(target_os = "linux")]
fn desktop() -> Whatever<farhand_linux::LinuxDesktop> {
    Ok(farhand_linux::LinuxDesktop::new(0)?)
}

#[cfg(windows)]
fn desktop() -> Whatever<farhand_windows::WindowsDesktop> {
    farhand_windows::use_real_pixels();
    Ok(farhand_windows::WindowsDesktop::new(1 << 20)?)
}

/// Notes where the pictures of the capture inside it are.
struct Watched {
    inside: Box<dyn ScreenCapture>,
    place: Rc<Cell<&'static str>>,
}

impl ScreenCapture for Watched {
    fn size(&self) -> (u32, u32) {
        self.inside.size()
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        let frame = self.inside.next_frame(timeout)?;
        if let Some(frame) = &frame {
            self.place.set(match &frame.pixels {
                Pixels::Cpu(_) => "in main memory",
                Pixels::DmaBuf(_) => "on the graphics card (DMA-BUF)",
                Pixels::Texture(_) => "on the graphics card (Direct3D 11)",
            });
        }
        Ok(frame)
    }

    fn set_pointer(&mut self, shown: bool) {
        self.inside.set_pointer(shown);
    }
}

/// The fastest, the middle one and the slowest but one in twenty.
fn typical(times: &mut [Duration]) -> String {
    times.sort();
    let at = |part: usize| {
        let time = times.get(times.len() * part / 100);
        time.map_or(0.0, |time| time.as_secs_f64() * 1000.0)
    };
    format!("{:.1} ms ({:.1} to {:.1})", at(50), at(0), at(95))
}

/// Says what comes next, and gives whoever writes it down a moment. A PC that
/// freezes then leaves the step that it froze in.
fn step(what: &str) {
    println!("    now: {what}");
    std::thread::sleep(Duration::from_millis(200));
}

fn measure(
    screen: &Screen,
    open: impl Fn(&CaptureOptions, bool) -> Result<Box<dyn ScreenCapture>> + 'static,
    input: &mut dyn InputSink,
) -> Whatever<()> {
    let request = VideoRequest {
        screen: screen.id,
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: None,
        max_fps: FPS,
        max_kbps: 30_000,
    };
    let options = CaptureOptions {
        screen: screen.id,
        max_fps: FPS,
    };
    let place = Rc::new(Cell::new("nowhere"));
    let noted = Rc::clone(&place);
    step("the capture and the encoder open");
    let start = Instant::now();
    let mut source = PipelineSource::new(
        &request,
        Box::new(move |memory| {
            Ok(Box::new(Watched {
                inside: open(&options, memory == Memory::Main)?,
                place: Rc::clone(&noted),
            }))
        }),
    )?;
    let opened = start.elapsed();
    step("the decoder opens");
    let start = Instant::now();
    let mut decoder = VideoDecoder::new()?;
    decoder.configure(&source.params())?;
    let started = opened + start.elapsed();
    println!("    started in {} ms", started.as_millis());
    step("the pointer moves, and pictures are taken, encoded and decoded");

    let (mut encoding, mut decoding) = (Vec::new(), Vec::new());
    let (mut bytes, mut held, mut turn) = (0, 0, 1.0_f32);
    let start = Instant::now();
    while start.elapsed() < MEASURE {
        input.send(&InputEvent::PointerBy { dx: turn, dy: 0.0 })?;
        turn = -turn;
        let Some(picture) = source.next(Duration::from_millis(20))? else {
            continue;
        };
        encoding.push(picture.encoded.duration_since(picture.captured));
        bytes += picture.bytes.len();
        let begun = Instant::now();
        held += u32::from(decoder.decode(&picture.bytes)?.is_none());
        decoding.push(begun.elapsed());
    }
    let encoder = source.encoder();
    let (width, height) = encoder.size();
    println!("    pictures come {}", place.get());
    println!("    encoder: {}, {width}x{height}", encoder.name());
    for failure in encoder.failures() {
        println!("      not {failure}");
    }
    let decoder = if decoder.on_graphics_card() {
        "graphics card"
    } else {
        "processor"
    };
    println!("    from the screen to encoded: {}", typical(&mut encoding));
    println!("    decoded on the {decoder}: {}", typical(&mut decoding));
    println!(
        "    {} pictures and {} kB in {} s, {held} held back",
        encoding.len(),
        bytes / 1000,
        MEASURE.as_secs()
    );
    Ok(())
}

fn check() -> Whatever<()> {
    step("the desktop, the mouse and the keyboard open");
    let desktop = desktop()?;
    #[cfg(target_os = "linux")]
    let (screens, mut input) = (desktop.screens()?, desktop.open_input()?);
    #[cfg(windows)]
    let (screens, mut input) = (desktop.screens(), desktop.open_input());
    step("the sound opens");
    match desktop.open_sound() {
        Ok(sound) => {
            let mut sound = OpusSource::new(Box::new(sound), 128)?;
            let start = Instant::now();
            let mut packets = 0;
            while start.elapsed() < Duration::from_secs(1) {
                packets += u32::from(sound.next(Duration::from_millis(50))?.is_some());
            }
            println!("Sound: opens, {packets} packets in 1 s (0 when nothing plays)");
        }
        Err(why) => println!("Sound: no: {why}"),
    }
    let desktop = Rc::new(desktop);
    for screen in &screens {
        println!("{}: {}x{}", screen.name, screen.width, screen.height);
        for (name, memory_only) in [("the way farhand does it", false), ("through memory", true)] {
            println!("  {name}");
            let desktop = Rc::clone(&desktop);
            let open = move |options: &CaptureOptions, main: bool| {
                let capture = desktop.open_capture(options, main || memory_only)?;
                Ok(Box::new(capture) as Box<dyn ScreenCapture>)
            };
            if let Err(why) = measure(screen, open, &mut input) {
                println!("    no: {why}");
            }
        }
    }
    Ok(())
}

fn main() {
    if std::env::args().any(|arg| arg == "-v") {
        show_ffmpeg_log();
    }
    if let Err(why) = check() {
        println!("Nothing to look at: {why}");
    }
}
