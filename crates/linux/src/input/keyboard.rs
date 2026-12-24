//! A keyboard of our own.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_keyboard::{KeyState, KeymapFormat};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use xkbcommon::xkb::{
    KeyDirection, Keycode, MOD_NAME_NUM, ModMask, STATE_LAYOUT_EFFECTIVE, STATE_MODS_DEPRESSED,
    STATE_MODS_LATCHED, STATE_MODS_LOCKED, State,
};

use super::keymap::{Layout, MadeUp, OFFSET, Press};

/// X11 programs look a letter up a moment after they are told of the key, so
/// a made-up layout stays at least this long.
const LINGER: Duration = Duration::from_millis(20);
/// After this many letters the programs get a moment to read them. Without
/// it, a long text overflows the connection of a program that is busy for a
/// blink, and the desktop closes that program.
const BURST: usize = 32;
const PAUSE: Duration = Duration::from_millis(8);

pub struct Keyboard {
    proxy: ZwpVirtualKeyboardV1,
    layout: Layout,
    /// Which modifiers and which language the keys sent so far add up to.
    state: State,
    held: BTreeSet<u32>,
    /// The person's keyboard went to this language while keys were held.
    language: Option<String>,
    made_up: Option<MadeUp>,
    /// When the made-up layout was last typed on, while the desktop has it.
    typed: Option<Instant>,
    started: Instant,
}

impl Keyboard {
    pub fn new(proxy: ZwpVirtualKeyboardV1, layout: Layout) -> Result<Self> {
        // The number block types numbers, as people expect.
        let locked = match layout.keymap.mod_get_index(MOD_NAME_NUM) {
            index if index < ModMask::BITS => 1 << index,
            _ => 0,
        };
        let state = at_rest(&layout, locked);
        let keyboard = Self {
            proxy,
            layout,
            state,
            held: BTreeSet::new(),
            language: None,
            made_up: None,
            typed: None,
            started: Instant::now(),
        };
        keyboard.give(&keyboard.layout.text)?;
        keyboard.send_modifiers();
        Ok(keyboard)
    }

    /// The person's own keyboard types in this language from now on. Ours
    /// follows once no key is held, because a key has to come up in the
    /// language it went down in.
    pub fn language(&mut self, language: String) {
        self.language = Some(language);
        self.follow();
    }

    fn follow(&mut self) {
        if !self.held.is_empty() {
            return;
        }
        let new = self.language.take();
        if new.is_some_and(|new| self.layout.switch(&new)) {
            let locked = self.state.serialize_mods(STATE_MODS_LOCKED);
            self.state = at_rest(&self.layout, locked);
            // A made-up layout has no languages. The own one brings it along.
            if self.typed.is_none() {
                self.send_modifiers();
            }
        }
    }

    pub fn key(&mut self, key: u32, down: bool) -> Result<()> {
        // Programs repeat a held key themselves, and one that isn't held
        // can't be let go of.
        if self.held.contains(&key) == down {
            return Ok(());
        }
        self.restore()?;
        if down {
            self.held.insert(key);
        } else {
            self.held.remove(&key);
        }
        self.send_key(key, down);
        let direction = if down {
            KeyDirection::Down
        } else {
            KeyDirection::Up
        };
        if self.state.update_key(Keycode::new(key + OFFSET), direction) != 0 {
            self.send_modifiers();
        }
        self.follow();
        Ok(())
    }

    pub fn tap(&mut self, key: u32) -> Result<()> {
        self.key(key, true)?;
        self.key(key, false)
    }

    pub fn release_all(&mut self) -> Result<()> {
        while let Some(key) = self.held.last().copied() {
            self.key(key, false)?;
        }
        Ok(())
    }

    /// Types a text without the keys that are held having a part in it.
    /// `flush` sends what was typed so far.
    pub fn text(&mut self, text: &str, mut flush: impl FnMut() -> Result<()>) -> Result<()> {
        let letters: Vec<char> = text
            .replace("\r\n", "\n")
            .chars()
            .map(|letter| if letter == '\r' { '\n' } else { letter })
            .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
            .collect();
        let own: Option<Vec<Press>> = letters.iter().map(|letter| self.own(*letter)).collect();
        // A space between two words is no reason to change back and forth.
        if let Some(own) = own.filter(|_| !self.fits(&letters)) {
            self.restore()?;
            self.press(&own, &mut flush)?;
            self.send_modifiers();
            return Ok(());
        }
        let mut rest = letters.as_slice();
        while !rest.is_empty() {
            self.make_up(rest)?;
            let key = |letter: &char| self.made_up.as_ref().and_then(|made| made.key(*letter));
            let presses: Vec<Press> = rest
                .iter()
                .map_while(key)
                .map(|key| Press {
                    key,
                    modifiers: 0,
                    group: 0,
                })
                .collect();
            self.press(&presses, &mut flush)?;
            self.typed = Some(Instant::now());
            // A layout has the letter it was made for, unless every key is
            // held. That letter is lost then, and the loop still ends.
            rest = rest.get(presses.len().max(1)..).unwrap_or_default();
        }
        // The made-up layout stays for the next word, which often needs it
        // again, and goes with the next key. Held keys can't wait that long:
        // a click with Ctrl down has to stay one.
        if !self.held.is_empty() {
            self.restore()?;
        }
        Ok(())
    }

    /// How the person's own layout types a letter, unless its key is held.
    fn own(&self, letter: char) -> Option<Press> {
        self.layout
            .press(letter)
            .filter(|press| !self.held.contains(&press.key))
    }

    /// Whether the desktop has a made-up layout now that can type all of it.
    fn fits(&self, letters: &[char]) -> bool {
        let known = self.made_up.as_ref().filter(|_| self.typed.is_some());
        known.is_some_and(|made| {
            letters.iter().all(|letter| made.key(*letter).is_some())
                && !made.keys().any(|key| self.held.contains(&key))
        })
    }

    /// Makes sure that the desktop has a layout for the start of `letters`.
    fn make_up(&mut self, letters: &[char]) -> Result<()> {
        if self.fits(letters) {
            return Ok(());
        }
        self.linger();
        // The last words' letters keep their place as long as there is room.
        let before = self.made_up.iter().flat_map(MadeUp::letters);
        let new = MadeUp::new(letters.iter().copied().chain(before), |key| {
            self.held.contains(&key)
        })?;
        self.give(&new.text)?;
        self.typed = Some(Instant::now());
        self.made_up = Some(new);
        Ok(())
    }

    /// Goes back to the person's own layout.
    fn restore(&mut self) -> Result<()> {
        if self.typed.is_none() {
            return Ok(());
        }
        self.linger();
        self.give(&self.layout.text)?;
        self.typed = None;
        self.send_modifiers();
        Ok(())
    }

    fn linger(&self) {
        if let Some(typed) = self.typed {
            // What was typed has to leave before the wait makes sense.
            if let Some(connection) = wayland_client::Proxy::backend(&self.proxy).upgrade() {
                _ = connection.flush();
            }
            sleep(LINGER.saturating_sub(typed.elapsed()));
        }
    }

    fn press(&self, presses: &[Press], flush: &mut impl FnMut() -> Result<()>) -> Result<()> {
        let mut last = None;
        for (count, press) in (1..).zip(presses) {
            let with = (press.modifiers, press.group);
            if last.replace(with) != Some(with) {
                self.proxy.modifiers(press.modifiers, 0, 0, press.group);
            }
            self.send_key(press.key, true);
            self.send_key(press.key, false);
            if count % BURST == 0 {
                flush()?;
                sleep(PAUSE);
            }
        }
        Ok(())
    }

    fn send_key(&self, key: u32, down: bool) {
        let state = if down {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        let time = self.started.elapsed().as_millis() as u32;
        self.proxy.key(time, key, state.into());
    }

    fn send_modifiers(&self) {
        let part = |part| self.state.serialize_mods(part);
        self.proxy.modifiers(
            part(STATE_MODS_DEPRESSED),
            part(STATE_MODS_LATCHED),
            part(STATE_MODS_LOCKED),
            self.state.serialize_layout(STATE_LAYOUT_EFFECTIVE),
        );
    }

    fn give(&self, layout: &str) -> Result<()> {
        let failed =
            |e: std::io::Error| Error::Failed(format!("The keyboard can't be set up: {e}."));
        let file =
            memfd_create("farhand-keys", MemfdFlags::CLOEXEC).map_err(|e| failed(e.into()))?;
        let mut file = File::from(file);
        // Desktops read it as a C string.
        file.write_all(layout.as_bytes()).map_err(failed)?;
        file.write_all(&[0]).map_err(failed)?;
        let size = layout.len() as u32 + 1;
        self.proxy
            .keymap(KeymapFormat::XkbV1.into(), file.as_fd(), size);
        Ok(())
    }
}

/// No key is down, and these modifiers stay on by themselves.
fn at_rest(layout: &Layout, locked: ModMask) -> State {
    let mut state = State::new(&layout.keymap);
    state.update_mask(0, 0, locked, 0, 0, layout.group);
    state
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        _ = self.release_all();
        self.proxy.destroy();
    }
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;
