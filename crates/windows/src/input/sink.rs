use std::collections::BTreeSet;
use std::sync::Arc;

use farhand_platform::{Error, InputSink, Result};
use farhand_proto::{InputEvent, Key, PointerButton, ScreenId, SystemKey, TouchPhase};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::INPUT;
use windows::Win32::UI::WindowsAndMessaging::{CURSORINFO, GetCursorInfo};

use super::blocked::Blocked;
use super::touch::Touch;
use super::{owed, post, system};
use crate::geometry::{Rect, Whole, on_a_screen};
use crate::keys::stroke;
use crate::screens::ScreenList;

/// What Windows calls a notch of the wheel.
const NOTCH: f64 = 120.0;
/// The furthest one event may go: past any desktop, and a hundred notches.
const FURTHEST: i32 = 100_000;
const MOST_WHEEL: i32 = 12_000;
/// Events posted in one go for a long text.
const BATCH: usize = 512;

/// How fingers reach this Windows.
enum Fingers {
    /// Not needed yet.
    Unknown,
    Real(Touch),
    /// It has no touch input for programs, so one finger is the mouse.
    Mouse(Option<u8>),
}

pub struct WindowsInput {
    screens: Arc<ScreenList>,
    keys: BTreeSet<Key>,
    /// Buttons held down, each with the release that fits its press.
    buttons: Vec<(PointerButton, INPUT)>,
    moved: [Whole; 2],
    wheel: [Whole; 2],
    fingers: Fingers,
    blocked: Blocked,
}

impl WindowsInput {
    pub(crate) fn open(screens: Arc<ScreenList>) -> Self {
        Self {
            screens,
            keys: BTreeSet::new(),
            buttons: Vec::new(),
            moved: Default::default(),
            wheel: Default::default(),
            fingers: Fingers::Unknown,
            blocked: Blocked::new(),
        }
    }

    fn perform(&mut self, event: &InputEvent) -> Result<()> {
        match event {
            InputEvent::PointerTo { screen, x, y } => {
                self.moved = Default::default();
                let place = self.place(*screen, *x, *y)?;
                post::post(&[post::move_to(place)])
            }
            InputEvent::PointerBy { dx, dy } => self.move_by(*dx, *dy),
            InputEvent::Button { button, down } => self.button(*button, *down),
            InputEvent::Scroll { dx, dy } => self.scroll(*dx, *dy),
            InputEvent::Touch {
                id,
                phase,
                screen,
                x,
                y,
            } => self.touch(*id, *phase, (*screen, *x, *y)),
            InputEvent::Key { key, down } => self.key(*key, *down),
            InputEvent::Text(text) => type_text(text),
            InputEvent::System(key) => system::press(*key),
            InputEvent::ReleaseAll => self.release_all(),
        }
    }

    /// Which window an event is for.
    fn aim(&self, event: &InputEvent) -> Aim {
        match event {
            InputEvent::Button { down: true, .. } | InputEvent::Scroll { .. } => {
                // A game that hides the pointer is in front.
                visible_pointer().map_or(Aim::Keys, Aim::At)
            }
            InputEvent::Touch {
                phase: TouchPhase::Down,
                screen,
                x,
                y,
                ..
            } => self.place(*screen, *x, *y).map_or(Aim::Nothing, Aim::At),
            InputEvent::Key { .. } | InputEvent::Text(_) => Aim::Keys,
            // Locking leads to the lock screen, which is no reason to
            // complain.
            InputEvent::System(SystemKey::Lock) | InputEvent::ReleaseAll => Aim::Nothing,
            InputEvent::System(_) => Aim::Keys,
            // The pointer goes over any window, and a release to the one
            // that got the press.
            InputEvent::PointerTo { .. }
            | InputEvent::PointerBy { .. }
            | InputEvent::Button { down: false, .. }
            | InputEvent::Touch { .. } => Aim::Nothing,
        }
    }

    /// The pixel of the desktop at a place on a screen.
    fn place(&self, screen: ScreenId, x: f32, y: f32) -> Result<(i32, i32)> {
        let places = self.screens.places();
        let screen = places.iter().find(|place| place.id == screen);
        let screen =
            screen.ok_or_else(|| Error::Failed("that screen isn't connected any more".into()))?;
        screen
            .rect
            .pixel(x, y)
            .ok_or_else(|| Error::Failed("the viewer sent a place that isn't one".into()))
    }

    fn move_by(&mut self, dx: f32, dy: f32) -> Result<()> {
        let [across, down] = &mut self.moved;
        let (dx, dy) = (
            across.add(f64::from(dx), FURTHEST),
            down.add(f64::from(dy), FURTHEST),
        );
        if (dx, dy) == (0, 0) {
            return Ok(());
        }
        // A visible pointer goes exactly as far as asked, whatever the
        // speed setting. A game hides it and reads the movements themselves,
        // which only a plain movement gives it.
        let Some((x, y)) = visible_pointer() else {
            return post::post(&[post::move_by(dx, dy)]);
        };
        let places = self.screens.places();
        let screens: Vec<Rect> = places.iter().map(|place| place.rect).collect();
        let to = on_a_screen((x.saturating_add(dx), y.saturating_add(dy)), &screens);
        post::post(&[post::move_to(to)])
    }

    fn button(&mut self, button: PointerButton, down: bool) -> Result<()> {
        let held = self.buttons.iter().position(|(held, _)| *held == button);
        match (held, down) {
            (None, true) => {
                let (press, release) = post::button(button);
                // Noted first: Windows may take the press and say it didn't.
                self.buttons.push((button, release));
                post::post(&[press])
            }
            (Some(index), false) => {
                let (_, release) = self.buttons.remove(index);
                post::post(&[release]).inspect_err(|_| self.buttons.push((button, release)))
            }
            (None, false) | (Some(_), true) => Ok(()),
        }
    }

    fn scroll(&mut self, dx: f32, dy: f32) -> Result<()> {
        let [across, down] = &mut self.wheel;
        // Windows counts up as positive, and right.
        let turns = [
            (true, across.add(f64::from(dx) * NOTCH, MOST_WHEEL)),
            (false, down.add(f64::from(dy) * -NOTCH, MOST_WHEEL)),
        ];
        let turns: Vec<INPUT> = turns
            .into_iter()
            .filter(|(_, amount)| *amount != 0)
            .map(|(sideways, amount)| post::wheel(sideways, amount))
            .collect();
        post::post(&turns)
    }

    fn touch(&mut self, id: u8, phase: TouchPhase, at: (ScreenId, f32, f32)) -> Result<()> {
        let (screen, x, y) = at;
        // One that leaves needs no place: it goes from where it was.
        let place = match phase {
            TouchPhase::Down | TouchPhase::Move => self.place(screen, x, y)?,
            TouchPhase::Up | TouchPhase::Cancel => (0, 0),
        };
        if matches!(self.fingers, Fingers::Unknown) {
            self.fingers = Touch::open().map_or(Fingers::Mouse(None), Fingers::Real);
        }
        match &mut self.fingers {
            Fingers::Real(touch) => {
                let corner = post::desktop();
                touch.send(id, phase, (place.0 - corner.x, place.1 - corner.y))
            }
            Fingers::Unknown => Ok(()),
            Fingers::Mouse(finger) => match (*finger, phase) {
                (None, TouchPhase::Down) => {
                    *finger = Some(id);
                    post::post(&[post::move_to(place)])?;
                    self.button(PointerButton::Left, true)
                }
                (Some(first), _) if first != id => Ok(()),
                (Some(_), TouchPhase::Down | TouchPhase::Move) => {
                    post::post(&[post::move_to(place)])
                }
                (Some(_), TouchPhase::Up | TouchPhase::Cancel) => {
                    *finger = None;
                    self.button(PointerButton::Left, false)
                }
                (None, TouchPhase::Move | TouchPhase::Up | TouchPhase::Cancel) => Ok(()),
            },
        }
    }

    fn key(&mut self, key: Key, down: bool) -> Result<()> {
        let stroke = stroke(key)
            .ok_or_else(|| Error::Unsupported("farhand doesn't know that key on Windows".into()))?;
        if down {
            // A key that is held repeats, as on a real keyboard.
            self.keys.insert(key);
            owed::pressed(key);
            return post::post(&[post::key(stroke, true)]);
        }
        if !self.keys.remove(&key) {
            return Ok(());
        }
        // Windows says nothing when a release doesn't arrive, and then the
        // key stays pressed for everyone.
        let arrives = self.blocked.check().is_ok();
        let sent = post::post(&[post::key(stroke, false)]);
        if !arrives || sent.is_err() || self.blocked.check().is_err() {
            owed::add(key);
        }
        sent
    }

    /// Goes on past what fails, so that one stuck key doesn't keep others.
    fn release_all(&mut self) -> Result<()> {
        let mut result = Ok(());
        for key in std::mem::take(&mut self.keys) {
            // Asked again, because `key` lets go only of what is held.
            self.keys.insert(key);
            result = result.and(self.key(key, false));
        }
        let held: Vec<_> = self.buttons.iter().map(|(button, _)| *button).collect();
        for button in held {
            result = result.and(self.button(button, false));
        }
        // Dropping the touch screen lifts its fingers.
        self.fingers = match std::mem::replace(&mut self.fingers, Fingers::Unknown) {
            Fingers::Unknown | Fingers::Real(_) => Fingers::Unknown,
            Fingers::Mouse(_) => Fingers::Mouse(None),
        };
        result
    }
}

/// The window that an event goes to, for the question whether Windows lets
/// it through.
#[derive(Clone, Copy)]
enum Aim {
    /// The one in front.
    Keys,
    /// The one at this place of the desktop.
    At((i32, i32)),
    /// None that matters.
    Nothing,
}

impl InputSink for WindowsInput {
    fn send(&mut self, event: &InputEvent) -> Result<()> {
        owed::settle(&mut self.blocked);
        let aim = self.aim(event);
        let reached = match aim {
            Aim::Keys | Aim::Nothing => Ok(()),
            Aim::At(place) => self.blocked.check_at(place),
        };
        let sent = self.perform(event);
        // What makes no sense here is always said.
        if matches!(sent, Err(Error::Unsupported(_))) {
            return sent;
        }
        let arrived = sent.and_then(|()| match aim {
            Aim::Keys => self.blocked.check(),
            Aim::Nothing | Aim::At(_) => reached,
        });
        self.blocked.seldom(arrived)
    }
}

impl Drop for WindowsInput {
    fn drop(&mut self) {
        _ = self.release_all();
    }
}

/// Where the pointer is, unless a program has hidden it.
fn visible_pointer() -> Option<(i32, i32)> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    // SAFETY: the pointer is to a live record that says its size.
    unsafe { GetCursorInfo(&raw mut info) }.ok()?;
    let POINT { x, y } = info.ptScreenPos;
    // Shown, or set aside by Windows itself because of a touch.
    (info.flags.0 != 0).then_some((x, y))
}

fn type_text(text: &str) -> Result<()> {
    let mut inputs = Vec::new();
    let tap = |key| {
        stroke(key).map_or(Vec::new(), |stroke| {
            vec![post::key(stroke, true), post::key(stroke, false)]
        })
    };
    let mut last = '\0';
    for character in text.chars() {
        match character {
            '\n' if last == '\r' => {}
            '\n' | '\r' => inputs.extend(tap(Key::ENTER)),
            '\t' => inputs.extend(tap(Key::TAB)),
            '\u{8}' => inputs.extend(tap(Key::BACKSPACE)),
            // Programs take the others for shortcuts.
            control if control.is_control() => {}
            other => inputs.extend(post::character(other)),
        }
        last = character;
        if inputs.len() >= BATCH {
            post::post(&inputs)?;
            inputs.clear();
        }
    }
    post::post(&inputs)
}
