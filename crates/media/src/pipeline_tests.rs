use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_platform::{Decoder, DmaBuf, Error, Frame, Pixels, Result, ScreenCapture, VideoSource};
use farhand_proto::{Codec, ScreenId, VideoRequest};

use crate::testing::{likeness, page, pattern};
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
