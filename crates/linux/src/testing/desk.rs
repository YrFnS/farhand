#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test looks for one kind of event among all"
)]

use farhand_platform::InputSink;
use farhand_proto::{InputEvent, Key, ScreenId, TouchPhase};

use super::{Seen, Sway, Window};
use crate::desktop::LinuxDesktop;
use crate::input::LinuxInput;

pub struct Desk {
    pub window: Window,
    pub input: LinuxInput,
    pub screen: ScreenId,
    pub sway: Sway,
}

/// A window that has the keyboard, and our own mouse and keyboard.
pub fn desk(config: &str) -> Desk {
    desk_opened(config, |_, desktop| desktop.open_input().unwrap())
}

/// The same with a mouse and keyboard that `open` gives.
pub fn desk_opened(config: &str, open: impl FnOnce(&Sway, &LinuxDesktop) -> LinuxInput) -> Desk {
    let sway = Sway::start(&format!("output HEADLESS-1 mode 1280x720\n{config}"));
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    let desktop = sway.desktop();
    let screen = desktop.screens().unwrap()[0].id;
    let input = open(&sway, &desktop);
    window.wait_for_input();
    Desk {
        window,
        input,
        screen,
        sway,
    }
}

impl Desk {
    pub fn send(&mut self, event: InputEvent) {
        self.input.send(&event).unwrap();
    }

    pub fn key(&mut self, key: Key, down: bool) {
        self.send(InputEvent::Key { key, down });
    }

    pub fn to(&mut self, x: f32, y: f32) {
        let screen = self.screen;
        self.send(InputEvent::PointerTo { screen, x, y });
    }

    pub fn touch(&mut self, id: u8, phase: TouchPhase, x: f32, y: f32) {
        let screen = self.screen;
        self.send(InputEvent::Touch {
            id,
            phase,
            screen,
            x,
            y,
        });
    }
}

pub fn typed(seen: &[Seen]) -> String {
    let texts = seen.iter().filter_map(|event| match event {
        Seen::Key(_, true, text) => Some(text.as_str()),
        _ => None,
    });
    texts.collect::<String>().replace('\r', "\n")
}

pub fn types(desk: &mut Desk, text: &str) -> Vec<Seen> {
    let (input, window) = (&mut desk.input, &mut desk.window);
    // The window reads while it is typed to, as every program does.
    let seen = std::thread::scope(|scope| {
        let reading = scope.spawn(|| window.see(|seen| typed(seen).len() >= text.len()));
        input.send(&InputEvent::Text(text.into())).unwrap();
        reading.join().unwrap()
    });
    assert_eq!(typed(&seen), text);
    seen
}

pub fn buttons(seen: &[Seen]) -> Vec<(u32, bool)> {
    let pressed = seen.iter().filter_map(|event| match event {
        Seen::Button(button, down) => Some((*button, *down)),
        _ => None,
    });
    pressed.collect()
}

pub fn near(seen: &Seen, x: f64, y: f64) -> bool {
    matches!(seen, Seen::Motion(a, b) if (a - x).abs() < 1.0 && (b - y).abs() < 1.0)
}
