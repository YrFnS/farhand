//! The mouse and the keyboard, by real key codes in the viewer's window.

use std::time::{Duration, Instant};

use farhand_linux::LinuxInput;
use farhand_linux::testing::{Seen, Window, buttons, eventually, near, typed};
use farhand_platform::InputSink;
use farhand_proto::{InputEvent, Key, PointerButton, ScreenId};

use crate::alone;
use crate::eyes::{keep, look};
use crate::pc::Pc;
use crate::picture::{Session, VIEWER, paired, pattern};

/// The hands of the person at a PC, on a mouse and keyboard of their own.
pub struct Hands {
    input: LinuxInput,
    screen: ScreenId,
    size: (f32, f32),
}

impl Hands {
    pub fn at(pc: &Pc) -> Self {
        let screen = pc.desktop.screens().unwrap().remove(0);
        let input = pc.desktop.open_input().unwrap();
        // They may be the first this desktop has, and its windows take a
        // moment to listen.
        std::thread::sleep(Duration::from_millis(300));
        Self {
            input,
            screen: screen.id,
            size: (screen.width as f32, screen.height as f32),
        }
    }

    pub fn send(&mut self, event: InputEvent) {
        self.input.send(&event).unwrap();
    }

    pub fn key(&mut self, key: Key, down: bool) {
        self.send(InputEvent::Key { key, down });
    }

    pub fn tap(&mut self, key: Key) {
        self.key(key, true);
        self.key(key, false);
    }

    /// To a pixel of the screen.
    pub fn to(&mut self, x: f32, y: f32) {
        self.send(InputEvent::PointerTo {
            screen: self.screen,
            x: x / self.size.0,
            y: y / self.size.1,
        });
    }

    pub fn button(&mut self, button: PointerButton, down: bool) {
        self.send(InputEvent::Button { button, down });
    }

    pub fn click(&mut self, x: f32, y: f32) {
        self.to(x, y);
        // A person takes a moment too, and a window may move under them.
        std::thread::sleep(Duration::from_millis(60));
        self.button(PointerButton::Left, true);
        std::thread::sleep(Duration::from_millis(40));
        self.button(PointerButton::Left, false);
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// A session whose host has one full-screen window that has the keyboard.
pub fn controlled(host: &str, viewer: &str) -> (Session, Window, Hands) {
    let mut session = paired(host, viewer, &|_| {});
    let mut window = Window::open(&session.host.sway.place, "HEADLESS-1");
    window.paint(pattern(window.size()));
    session.start();
    session.connect();
    session.wait_for_picture();
    let hands = Hands::at(&session.viewer);
    window.wait_for_input();
    (session, window, hands)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn typing_arrives_as_typed() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1280x720";
    let (_session, mut window, mut hands) = controlled(config, config);
    hands.key(Key::SHIFT_LEFT, true);
    hands.tap(Key::H);
    hands.key(Key::SHIFT_LEFT, false);
    let rest = [
        Key::E,
        Key::L,
        Key::L,
        Key::O,
        Key::SPACE,
        Key::DIGIT_7,
        Key::ENTER,
    ];
    for key in rest {
        hands.tap(key);
    }
    // Enter comes up in a message of its own, a moment after it went down.
    let enter = |s: &Seen| matches!(s, Seen::Key(28, false, _));
    let seen = window.see(|seen| seen.iter().any(enter));
    assert_eq!(typed(&seen), "Hello 7\n");
    let ups = seen.iter().filter(|s| matches!(s, Seen::Key(_, false, _)));
    assert_eq!(ups.count(), 9, "{seen:?}");

    // A chord of the system's: farhand asked for those too.
    hands.key(Key::META_LEFT, true);
    hands.tap(Key::D);
    hands.key(Key::META_LEFT, false);
    window.see(|seen| seen.iter().any(|s| matches!(s, Seen::Key(125, false, _))));
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_mouse_lands_where_it_points() {
    let _alone = alone();
    let host = "output HEADLESS-1 mode 1280x720";
    // Bars above and below: the picture is 1000 by 563 and starts at 168.
    let (_session, mut window, mut hands) = controlled(host, "output HEADLESS-1 mode 1000x900");
    let shown = |x: f64, y: f64| (x / 1280.0 * 1000.0, y / 720.0 * 563.0 + 168.0);
    for (x, y) in [
        (640.0, 360.0),
        (3.0, 3.0),
        (1277.0, 717.0),
        (201.0, 77.0),
        (900.5, 600.0),
    ] {
        let at = shown(x, y);
        hands.to(at.0 as f32, at.1 as f32);
        let seen = window.see(|seen| seen.iter().any(|s| near2(s, x, y)));
        drop(seen);
    }
    // On a bar the nearest edge counts, and a click there does nothing.
    hands.to(500.0, 850.0);
    window.see(|seen| seen.iter().any(|s| near2(s, 640.0, 720.0)));
    hands.button(PointerButton::Left, true);
    hands.button(PointerButton::Left, false);
    let at = shown(100.0, 100.0);
    hands.to(at.0 as f32, at.1 as f32);
    hands.button(PointerButton::Right, true);
    hands.button(PointerButton::Right, false);
    let seen = window.see(|seen| buttons(seen).len() >= 2);
    assert_eq!(buttons(&seen), [(0x111, true), (0x111, false)]);

    hands.send(InputEvent::Scroll { dx: 0.0, dy: 1.0 });
    window.see(|seen| seen.contains(&Seen::Notches(0, 120)));

    // Ctrl and the wheel come closer. The pointer's place in the window is
    // the part of the picture that is shown.
    hands.key(Key::CONTROL_LEFT, true);
    for _ in 0..4 {
        hands.send(InputEvent::Scroll { dx: 0.0, dy: -1.0 });
    }
    hands.key(Key::CONTROL_LEFT, false);
    let seen = window.see(|seen| seen.iter().any(|s| matches!(s, Seen::Key(29, false, _))));
    assert!(
        !seen.iter().any(|s| matches!(s, Seen::Notches(..))),
        "{seen:?}"
    );
    let zoom = 1.2_f64.powi(4);
    for (x, y) in [(0.5, 0.5), (0.0, 0.0), (0.999, 0.999), (0.25, 0.7)] {
        hands.to((x * 1000.0) as f32, (y * 900.0) as f32);
        let place = |part: f64, window: f64, picture: f64| {
            let start = if picture <= window {
                (window - picture) / 2.0
            } else {
                (window - picture) * part
            };
            ((part * window - start) / picture).clamp(0.0, 1.0)
        };
        let wanted = (
            place(x, 1000.0, 1000.0 * zoom) * 1280.0,
            place(y, 900.0, 562.5 * zoom) * 720.0,
        );
        window.see(|seen| seen.iter().any(|s| near2(s, wanted.0, wanted.1)));
    }
}

/// Turns it on or off.
fn game_mouse(hands: &mut Hands) {
    let held = [Key::CONTROL_LEFT, Key::ALT_LEFT, Key::SHIFT_LEFT];
    for key in held {
        hands.key(key, true);
    }
    hands.tap(Key::M);
    for key in held {
        hands.key(key, false);
    }
    std::thread::sleep(Duration::from_millis(300));
}

/// A game wants to know how far the mouse went, not where it is.
#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_game_mouse_moves_by_steps_and_lets_go_again() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1280x720";
    let (_session, mut window, mut hands) = controlled(config, config);
    hands.to(640.0, 360.0);
    window.see(|seen| seen.iter().any(|s| near(s, 640.0, 360.0)));
    game_mouse(&mut hands);
    for _ in 0..10 {
        hands.send(InputEvent::PointerBy { dx: 12.0, dy: -7.0 });
        std::thread::sleep(Duration::from_millis(5));
    }
    window.see(|seen| seen.iter().any(|s| near2(s, 760.0, 290.0)));
    game_mouse(&mut hands);
    hands.to(100.0, 100.0);
    window.see(|seen| seen.iter().any(|s| near2(s, 100.0, 100.0)));
}

/// What the window then says has buttons, and they need the pointer.
#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_game_mouse_ends_with_the_connection() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1280x720";
    let (mut session, mut window, mut hands) = controlled(config, config);
    hands.to(640.0, 360.0);
    window.see(|seen| seen.iter().any(|s| near(s, 640.0, 360.0)));
    game_mouse(&mut hands);
    session.host.kill();
    std::thread::sleep(Duration::from_secs(8));
    assert!(session.viewer.window(VIEWER).is_some());
    // Close, beside Try now.
    hands.click(734.0, 390.0);
    keep("game-mouse-over", &look(&session.viewer, 0));
    eventually("the window closes", || {
        session.viewer.window(VIEWER).is_none().then_some(())
    });
}

/// Within a pixel and a half: the viewer's own pixels are larger than the
/// host's here.
fn near2(seen: &Seen, x: f64, y: f64) -> bool {
    near(seen, x, y)
        || matches!(seen, Seen::Motion(a, b) if (a - x).abs() < 1.5 && (b - y).abs() < 1.5)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn nothing_stays_pressed_when_the_viewer_dies() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1280x720";
    let (mut session, mut window, mut hands) = controlled(config, config);
    hands.to(640.0, 360.0);
    hands.key(Key::SHIFT_LEFT, true);
    hands.key(Key::D, true);
    hands.button(PointerButton::Left, true);
    window.see(|seen| seen.contains(&Seen::Button(0x110, true)));
    let start = Instant::now();
    session.viewer.kill();
    let let_go = |seen: &[Seen]| {
        [42, 32].iter().all(|code| {
            seen.iter()
                .any(|s| matches!(s, Seen::Key(c, false, _) if c == code))
        }) && seen.contains(&Seen::Button(0x110, false))
    };
    window.see_within(Duration::from_secs(15), let_go);
    println!("let go after {:.1} s", start.elapsed().as_secs_f32());
}
