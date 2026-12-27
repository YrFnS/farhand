use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_platform::{Decoder, DmaBuf, Error, Frame, Pixels, Result, ScreenCapture, VideoSource};
use farhand_proto::{Codec, ScreenId, VideoRequest};

use crate::testing::{likeness, likeness_in, page, pattern};
use crate::{Memory, OpenCapture, PipelineSource, VideoDecoder};

const SHORT: Duration = Duration::from_millis(5);

/// What the screen will show, and which captures were opened and closed.
#[derive(Default)]
struct Desk {
    frames: VecDeque<Frame>,
    log: Vec<String>,
}

struct Fake(Rc<RefCell<Desk>>);

impl ScreenCapture for Fake {
    fn size(&self) -> (u32, u32) {
        (0, 0)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        let next = self.0.borrow_mut().frames.pop_front();
        if next.is_none() {
            std::thread::sleep(timeout.min(SHORT));
        }
        Ok(next)
    }

    fn set_pointer(&mut self, shown: bool) {
        self.0.borrow_mut().log.push(format!("pointer {shown}"));
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.0.borrow_mut().log.push("closed".into());
    }
}

fn request() -> VideoRequest {
    VideoRequest {
        screen: ScreenId(7),
        codecs: vec![Codec::H264],
        fit: Some((320, 320)),
        max_fps: 60,
        max_kbps: 2_000,
    }
}

fn desk(frames: impl IntoIterator<Item = Frame>) -> Rc<RefCell<Desk>> {
    Rc::new(RefCell::new(Desk {
        frames: frames.into_iter().collect(),
        log: Vec::new(),
    }))
}

fn opener(desk: &Rc<RefCell<Desk>>) -> OpenCapture {
    let desk = Rc::clone(desk);
    Box::new(move |memory| {
        let mut inner = desk.borrow_mut();
        inner.log.push(format!("{memory:?}"));
        if memory == Memory::Main {
            // A capture in main memory shows the same screen from there on.
            inner.frames = (0..3).map(|t| pattern(320, 240, t).frame()).collect();
        }
        Ok(Box::new(Fake(Rc::clone(&desk))))
    })
}

/// A picture that claims to be on a graphics card.
fn on_card() -> Frame {
    Frame {
        captured: Instant::now(),
        width: 320,
        height: 240,
        pixels: Pixels::DmaBuf(DmaBuf {
            fourcc: 0,
            modifier: 0,
            planes: Vec::new(),
            owner: Arc::new(()),
        }),
    }
}

#[test]
fn a_still_screen_gives_a_key_frame_then_gets_sharp_then_rests() {
    let desk = desk([pattern(640, 480, 0).frame()]);
    let mut source = PipelineSource::new(&request(), opener(&desk)).unwrap();
    let params = source.params();
    assert_eq!((params.screen, params.codec), (ScreenId(7), Codec::H264));
    assert_eq!((params.width, params.height, params.fps), (320, 240, 60));
    let mut decoder = VideoDecoder::software().unwrap();
    decoder.configure(&params).unwrap();

    let first = source.next(SHORT).unwrap().expect("the picture there is");
    assert!(first.key);
    decoder.decode(&first.bytes).unwrap().unwrap();
    let start = Instant::now();
    let mut repeats = 0;
    while start.elapsed() < Duration::from_secs(1) {
        if let Some(picture) = source.next(SHORT).unwrap() {
            assert!(!picture.key);
            decoder.decode(&picture.bytes).unwrap().unwrap();
            repeats += 1;
        }
    }
    assert!((1..=60).contains(&repeats), "{repeats} repeats");
    assert!(source.next(Duration::from_millis(100)).unwrap().is_none());

    // Still nothing changes, but a viewer lost its place.
    source.request_key_frame();
    let start = Instant::now();
    assert!(source.next(Duration::from_secs(5)).unwrap().unwrap().key);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_changed_screen_is_sent_as_it_is_now() {
    let desk = desk([pattern(320, 240, 0).frame()]);
    let mut source = PipelineSource::new(&request(), opener(&desk)).unwrap();
    let mut decoder = VideoDecoder::software().unwrap();
    decoder.configure(&source.params()).unwrap();
    for time in 1..10 {
        let frame = pattern(320, 240, time).frame();
        let captured = frame.captured;
        desk.borrow_mut().frames.push_back(frame);
        let picture = source.next(SHORT).unwrap().unwrap();
        assert_eq!((picture.key, picture.captured), (time == 1, captured));
        let shown = decoder.decode(&picture.bytes).unwrap().unwrap();
        assert!(likeness(&shown, &pattern(320, 240, time)) > 22.0);
    }
}

#[test]
fn a_screen_that_turns_changes_the_params_with_a_key_frame() {
    let desk = desk([pattern(640, 480, 0).frame()]);
    let mut source = PipelineSource::new(&request(), opener(&desk)).unwrap();
    source.next(SHORT).unwrap().unwrap();
    desk.borrow_mut()
        .frames
        .push_back(pattern(480, 640, 1).frame());
    assert_eq!(source.params().width, 320);
    assert!(source.next(SHORT).unwrap().unwrap().key);
    assert_eq!((source.params().width, source.params().height), (240, 320));
    assert_eq!(source.params().screen, ScreenId(7));
}

#[test]
fn main_memory_takes_over_when_no_encoder_reads_the_card() {
    let desk = desk([on_card()]);
    let mut source = PipelineSource::new(&request(), opener(&desk)).unwrap();
    assert!(source.next(SHORT).unwrap().unwrap().key);
    // The first capture is closed before the second opens.
    assert_eq!(desk.borrow().log, ["Any", "closed", "Main"]);
}

#[test]
fn main_memory_takes_over_when_the_card_fails_later() {
    let desk = desk([pattern(320, 240, 0).frame(), on_card()]);
    let mut source = PipelineSource::new(&request(), opener(&desk)).unwrap();
    source.set_pointer(false);
    assert!(source.next(SHORT).unwrap().unwrap().key);
    // The second is told of the pointer too.
    let log = ["Any", "pointer false", "closed", "Main", "pointer false"];
    assert_eq!(desk.borrow().log, log);
    assert!(!source.next(SHORT).unwrap().unwrap().key);
    // It doesn't try a third time.
    desk.borrow_mut().frames.push_front(on_card());
    assert!(matches!(source.next(SHORT), Err(Error::Unsupported(_))));
}

#[test]
fn text_gets_readable_on_a_slow_network_too() {
    let (width, height) = (772, 540);
    let whole = page(width, height);
    let desk = desk([page(width, height).frame()]);
    let request = VideoRequest {
        fit: None,
        max_kbps: 1_000,
        ..request()
    };
    let mut source = PipelineSource::new(&request, opener(&desk)).unwrap();
    let mut decoder = VideoDecoder::software().unwrap();
    decoder.configure(&source.params()).unwrap();
    let mut bytes = 0;
    let mut shown = None;
    // Until the source has nothing more to say.
    while let Some(picture) = source.next(Duration::from_millis(300)).unwrap() {
        bytes += picture.bytes.len();
        shown = decoder.decode(&picture.bytes).unwrap();
        assert!(bytes < 300_000, "it goes on for ever");
    }
    let seen = likeness(&shown.unwrap(), &whole);
    assert!(seen > 28.0, "{seen:.1} dB after {bytes} bytes");
}

/// A window full of text stands still before a wallpaper that never does, so
/// the screen never rests. Each new picture sharpens the text all the same.
#[test]
fn text_gets_readable_beside_what_always_moves() {
    let (width, height) = (640, 480);
    let text = |y: u32| (120..360).contains(&y);
    let line = |width: u32| width as usize * 4;
    let screen = |time: u32| {
        let mut screen = pattern(width, height, time);
        let page = page(width, height);
        let window = 120 * line(width)..360 * line(width);
        screen.bytes[window.clone()].copy_from_slice(&page.bytes[window]);
        // `pattern` moves in its middle, and here the edges have to.
        for y in (0..height).filter(|y| !text(*y)) {
            for x in 0..width {
                let bright = ((x + time * 5) / 9 * ((y + time * 3) / 7) % 8 * 32) as u8;
                let at = y as usize * line(width) + x as usize * 4;
                screen.bytes[at..at + 3].fill(bright);
            }
        }
        screen
    };
    let request = VideoRequest {
        fit: None,
        max_kbps: 4_000,
        ..request()
    };
    let desk = desk((0..91).map(|time| screen(time).frame()));
    let mut source = PipelineSource::new(&request, opener(&desk)).unwrap();
    let mut decoder = VideoDecoder::software().unwrap();
    decoder.configure(&source.params()).unwrap();
    let mut seen = Vec::new();
    for time in 1..=90 {
        let picture = source.next(SHORT).unwrap().unwrap();
        let shown = decoder.decode(&picture.bytes).unwrap().unwrap();
        if [1, 90].contains(&time) {
            seen.push(likeness_in(&shown, &page(width, height), 120..360));
        }
    }
    assert!(seen[0] < 20.0 && seen[1] > 28.0, "{seen:.1?} dB");
}

/// Not a test but a measurement, for a graphics card that is there:
/// `cargo test --release -p farhand-media -- --ignored --nocapture slow_line`
#[test]
#[ignore = "measures, and takes a while"]
fn slow_line() {
    let (width, height) = (2560, 1440);
    let whole = page(width, height);
    for kbps in [1_000, 3_000] {
        let desk = desk([page(width, height).frame()]);
        let request = VideoRequest {
            fit: None,
            max_kbps: kbps,
            ..request()
        };
        let mut source = PipelineSource::new(&request, opener(&desk)).unwrap();
        let mut decoder = VideoDecoder::software().unwrap();
        decoder.configure(&source.params()).unwrap();
        let (start, mut bytes, mut readable) = (Instant::now(), 0, None);
        let mut last = 0.0;
        while start.elapsed() < Duration::from_secs(20) {
            let Some(picture) = source.next(Duration::from_millis(500)).unwrap() else {
                break;
            };
            bytes += picture.bytes.len();
            if let Some(shown) = decoder.decode(&picture.bytes).unwrap() {
                last = likeness(&shown, &whole);
                if last > 28.0 && readable.is_none() {
                    readable = Some((start.elapsed(), bytes));
                }
            }
        }
        println!(
            "{kbps} kbit/s: readable after {readable:?}, at the end {last:.1} dB and {bytes} bytes"
        );
    }
}
