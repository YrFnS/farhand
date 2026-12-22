//! Which keys go to the host, which stay here, and what the host still holds
//! down.

use std::collections::BTreeSet;

use farhand_proto::{InputEvent, Key, Platform};

use super::keys::us_letter;

/// What this app does itself when it has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Local {
    FullScreen,
    /// Take or let go of the system's shortcuts and the pointer.
    Grab,
    GameMouse,
    Stats,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Send(Vec<InputEvent>),
    Local(Local, Vec<InputEvent>),
    Nothing,
}

/// One press or release, as the window system told it.
#[derive(Debug, Clone, Copy)]
pub struct Press<'a> {
    pub key: Key,
    pub down: bool,
    pub repeat: bool,
    /// What it types here, by this PC's layout.
    pub text: Option<&'a str>,
}

pub struct Router {
    host: Platform,
    held: BTreeSet<Key>,
    /// Pressed here for a shortcut of ours, or typed as text: the release is
    /// ours too.
    kept: BTreeSet<Key>,
}

const CHORD: [(Key, Local); 4] = [
    (Key::Z, Local::Grab),
    (Key::M, Local::GameMouse),
    (Key::S, Local::Stats),
    (Key::F, Local::FullScreen),
];

impl Router {
    pub fn new(host: Platform) -> Self {
        Self {
            host,
            held: BTreeSet::new(),
            kept: BTreeSet::new(),
        }
    }

    /// Known only once the host has said hello.
    pub fn set_host(&mut self, host: Platform) {
        self.host = host;
    }

    pub fn press(&mut self, press: Press<'_>) -> Outcome {
        if press.down {
            self.down(press)
        } else if self.kept.remove(&press.key) {
            Outcome::Nothing
        } else if self.held.remove(&press.key) {
            Outcome::Send(vec![InputEvent::Key {
                key: press.key,
                down: false,
            }])
        } else {
            Outcome::Nothing
        }
    }

    fn down(&mut self, press: Press<'_>) -> Outcome {
        let key = press.key;
        if self.kept.contains(&key) {
            // A held letter that goes as text repeats as text.
            return match self.text(press) {
                Some(text) if press.repeat => Outcome::Send(vec![text]),
                Some(_) | None => Outcome::Nothing,
            };
        }
        if self.held.contains(&key) || press.repeat {
            // Windows doesn't repeat a key by itself when a program presses
            // it. Linux and Android do.
            return if self.host == Platform::Windows && self.held.contains(&key) {
                Outcome::Send(vec![InputEvent::Key { key, down: true }])
            } else {
                Outcome::Nothing
            };
        }
        if let Some(local) = self.shortcut(key) {
            let mut let_go = Vec::new();
            if !self.held.is_empty() {
                // Its release may never come here once the grab is gone.
                let_go.push(InputEvent::ReleaseAll);
                self.kept.append(&mut self.held);
            }
            self.kept.insert(key);
            return Outcome::Local(local, let_go);
        }
        if let Some(text) = self.text(press) {
            self.kept.insert(key);
            return Outcome::Send(vec![text]);
        }
        self.held.insert(key);
        Outcome::Send(vec![InputEvent::Key { key, down: true }])
    }

    fn shortcut(&self, key: Key) -> Option<Local> {
        if key == Key::F11 && !self.any_modifier() {
            return Some(Local::FullScreen);
        }
        let chord = self.control() && self.alt() && self.shift();
        CHORD
            .iter()
            .find_map(|(known, local)| (chord && *known == key).then_some(*local))
    }

    /// An Android phone reads keys as if they were on a US keyboard. A letter
    /// that this PC's layout makes different goes as text instead.
    fn text(&self, press: Press<'_>) -> Option<InputEvent> {
        if self.host != Platform::Android || self.control() || self.meta() {
            return None;
        }
        let text = press.text?;
        if text.is_empty() || text.chars().any(char::is_control) {
            return None;
        }
        let mut letters = text.chars();
        let same = match (letters.next(), letters.next()) {
            (Some(letter), None) => {
                us_letter(press.key, self.shift()) == Some(letter)
                    || us_letter(press.key, !self.shift()) == Some(letter)
                    || (Key::NUMPAD_DIVIDE..=Key::NUMPAD_DECIMAL).contains(&press.key)
            }
            _ => false,
        };
        (!same).then(|| InputEvent::Text(text.to_owned()))
    }

    /// The window lost the keyboard: nothing may stay pressed over there.
    pub fn release(&mut self) -> Option<InputEvent> {
        self.kept.clear();
        let any = !self.held.is_empty();
        self.held.clear();
        any.then_some(InputEvent::ReleaseAll)
    }

    fn holds(&self, keys: [Key; 2]) -> bool {
        keys.iter().any(|key| self.held.contains(key))
    }

    fn control(&self) -> bool {
        self.holds([Key::CONTROL_LEFT, Key::CONTROL_RIGHT])
    }

    fn shift(&self) -> bool {
        self.holds([Key::SHIFT_LEFT, Key::SHIFT_RIGHT])
    }

    fn alt(&self) -> bool {
        self.holds([Key::ALT_LEFT, Key::ALT_RIGHT])
    }

    fn meta(&self) -> bool {
        self.holds([Key::META_LEFT, Key::META_RIGHT])
    }

    /// Ctrl and the wheel zoom here, so the picture asks this too.
    pub fn zooming(&self) -> bool {
        self.control() && !self.alt() && !self.shift() && !self.meta()
    }

    fn any_modifier(&self) -> bool {
        self.control() || self.shift() || self.alt() || self.meta()
    }
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
