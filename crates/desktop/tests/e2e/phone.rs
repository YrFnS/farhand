//! An Android phone as the host. Its core and its pictures are real, and
//! what it is told to press is written down.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use farhand_linux::testing::eventually;
use farhand_media::PipelineSource;
use farhand_platform::{
    CpuPixels, Error, Frame, HostBackend, InputSink, PixelFormat, Pixels, Plane, Result,
    ScreenCapture, VideoSource,
};
use farhand_proto::{InputEvent, Key, Platform, Screen, ScreenId, SystemKey, VideoRequest};

use crate::alone;
use crate::eyes::{apart, keep, look, pixel};
use crate::input::Hands;
use crate::pc::{Core, Pc, pair_with};
use crate::picture::VIEWER;

pub const SIZE: (u32, u32) = (720, 1280);

#[derive(Default)]
struct Phone {
    notes: Arc<Mutex<Vec<InputEvent>>>,
    /// Its pictures can't go on.
    broken: Arc<AtomicBool>,
}

impl HostBackend for Phone {
    fn screens(&self) -> Result<Vec<Screen>> {
        Ok(vec![Screen {
            id: ScreenId(0),
            name: "Phone".into(),
            width: SIZE.0,
            height: SIZE.1,
            primary: true,
        }])
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        let broken = self.broken.clone();
        let open = Box::new(move |_| -> Result<Box<dyn ScreenCapture>> {
            let broken = broken.clone();
            Ok(Box::new(Still::new(broken)))
        });
        Ok(Box::new(PipelineSource::new(request, open)?))
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        Ok(Box::new(Notes(self.notes.clone())))
    }
}

/// A green screen on which nothing happens.
pub struct Still {
    new: bool,
    broken: Arc<AtomicBool>,
}

impl Still {
    pub fn new(broken: Arc<AtomicBool>) -> Self {
        Self { new: true, broken }
    }
}

impl ScreenCapture for Still {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(Error::Failed("the camera is in the way".into()));
        }
        if !std::mem::take(&mut self.new) {
            std::thread::sleep(timeout);
            return Ok(None);
        }
        let stride = SIZE.0 as usize * 4;
        Ok(Some(Frame {
            captured: Instant::now(),
            width: SIZE.0,
            height: SIZE.1,
            pixels: Pixels::Cpu(CpuPixels {
                format: PixelFormat::Bgrx,
                planes: vec![Plane { offset: 0, stride }],
                bytes: Arc::new([0x30_u8, 0xA0, 0x40, 0].repeat((SIZE.0 * SIZE.1) as usize)),
            }),
        }))
    }

    fn set_pointer(&mut self, _shown: bool) {}
}

struct Notes(Arc<Mutex<Vec<InputEvent>>>);

impl InputSink for Notes {
    fn send(&mut self, event: &InputEvent) -> Result<()> {
        self.0.lock().unwrap().push(event.clone());
        Ok(())
    }
}

/// Both ends of a session.
struct At {
    viewer: Pc,
    _phone: Core,
}

/// A PC looks at the phone, with the pointer on its picture.
fn looked_at(phone: Phone) -> (At, Hands) {
    let mut viewer = Pc::new("laptop", "output HEADLESS-1 mode 1000x700");
    let home = viewer.sway.folder.join("phone");
    let phone = Core::start("phone", Platform::Android, &home, Arc::new(phone), &|_| {});
    pair_with(&phone, &viewer, &|_| {});
    viewer.start(&["--background"]);
    viewer.ask(&["connect", "phone"]).unwrap();
    eventually("the viewer's window", || viewer.window(VIEWER));
    eventually("the phone's screen", || {
        let frame = look(&viewer, 0);
        (apart(pixel(&frame, 500, 350), 0x40_A0_30) < 12).then_some(())
    });
    let mut hands = Hands::at(&viewer);
    hands.to(500.0, 350.0);
    let _phone = phone;
    (At { viewer, _phone }, hands)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_phone_gets_letters_of_every_language_and_its_own_buttons() {
    let _alone = alone();
    let phone = Phone::default();
    let notes = phone.notes.clone();
    let (at, mut hands) = looked_at(phone);
    let taken = || std::mem::take(&mut *notes.lock().unwrap());
    let until = |what: &str, enough: &dyn Fn(&[InputEvent]) -> bool| {
        eventually(what, || enough(&notes.lock().unwrap()).then_some(()));
        std::thread::sleep(Duration::from_millis(200));
        taken()
    };
    // What a US keyboard types goes as keys: the phone has their repeat and
    // its own shortcuts.
    hands.key(Key::SHIFT_LEFT, true);
    hands.tap(Key::A);
    hands.key(Key::SHIFT_LEFT, false);
    let up = |key| InputEvent::Key { key, down: false };
    let keys = until("the keys", &|seen| seen.contains(&up(Key::SHIFT_LEFT)));
    let keys: Vec<_> = keys
        .into_iter()
        .filter(|event| matches!(event, InputEvent::Key { .. } | InputEvent::Text(_)))
        .collect();
    let down = |key| InputEvent::Key { key, down: true };
    let (shift, a) = (Key::SHIFT_LEFT, Key::A);
    assert_eq!(keys, [down(shift), down(a), up(a), up(shift)]);

    // Other letters go as text, also from keys that no keyboard has.
    let text = "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{e9}\u{df}\u{20ac}";
    hands.send(InputEvent::Text(text.into()));
    let letters = |seen: &[InputEvent]| -> String {
        let texts = seen.iter().map(|event| {
            if let InputEvent::Text(text) = event {
                return text.as_str();
            }
            let (key, down) = (Key::SPACE, true);
            if *event == (InputEvent::Key { key, down }) {
                " "
            } else {
                ""
            }
        });
        texts.collect()
    };
    let seen = until("the letters", &|seen| {
        letters(seen).chars().count() >= text.chars().count()
    });
    assert_eq!(letters(&seen), text, "{seen:?}");

    // Its own buttons are in the bar.
    hands.click(500.0, 7.0);
    std::thread::sleep(Duration::from_millis(400));
    keep("phone", &look(&at.viewer, 0));
    taken();
    hands.click(558.0, 22.0);
    let seen = until("a button", &|seen| {
        seen.iter().any(|e| matches!(e, InputEvent::System(_)))
    });
    println!("{seen:?}");
    assert!(
        seen.contains(&InputEvent::System(SystemKey::Back)),
        "{seen:?}"
    );
}

/// The session goes on without its picture, so its end can't be what lets go.
#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_held_key_is_let_go_of_when_only_the_picture_stops() {
    let _alone = alone();
    let phone = Phone::default();
    let (notes, broken) = (phone.notes.clone(), phone.broken.clone());
    let (at, mut hands) = looked_at(phone);
    let seen = |wanted: InputEvent| notes.lock().unwrap().contains(&wanted);
    let key = Key::SHIFT_LEFT;
    hands.key(key, true);
    let down = InputEvent::Key { key, down: true };
    eventually("the key", || seen(down.clone()).then_some(()));
    broken.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_secs(1));
    hands.key(key, false);
    std::thread::sleep(Duration::from_secs(1));
    keep("phone-stopped", &look(&at.viewer, 0));
    let said = at.viewer.ask(&["status"]).unwrap();
    assert!(!said.contains("Nothing is connected"), "{said}");
    let up = InputEvent::Key { key, down: false };
    assert!(
        seen(up) || seen(InputEvent::ReleaseAll),
        "{:?}",
        notes.lock().unwrap()
    );
}
