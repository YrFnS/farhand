//! Keyboard layouts: the person's own, and one made up for letters that it
//! doesn't have.

use std::collections::HashMap;
use std::fmt::Write;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;

use farhand_platform::{Error, Result};
use xkbcommon::xkb::{
    COMPILE_NO_FLAGS, CONTEXT_NO_FLAGS, Context, KEYMAP_FORMAT_TEXT_V1, Keycode, Keymap, ModMask,
    keysym_to_utf32,
};

use super::keycodes::{ENTER, SPACE, TAB};
use crate::hyprland::MainKeyboard;

/// Layouts count keys from 8, Linux from 0.
pub const OFFSET: u32 = 8;
/// Marks a made-up layout, so that a second session doesn't take it for the
/// person's own.
const MARK: &str = "farhand_text";
const LARGEST: u32 = 4 << 20;
/// X11 programs know no higher ones.
const LAST_KEY: u32 = 255;

/// Keys that a made-up layout puts letters on: the ones that hold letters,
/// digits and signs on every keyboard, since some programs give the others a
/// meaning of their own.
const LETTER_KEYS: [std::ops::RangeInclusive<u32>; 6] =
    [2..=13, 16..=27, 30..=41, 43..=43, 44..=53, 86..=86];

/// How to type one letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    pub key: u32,
    pub modifiers: ModMask,
    pub group: u32,
}

pub struct Layout {
    pub keymap: Keymap,
    pub text: String,
    /// The language in use, by its place in the layout.
    pub group: u32,
    letters: HashMap<char, Press>,
}

impl Layout {
    /// `sent` is what the desktop gives every program; `known` is what
    /// Hyprland says about the keyboard.
    pub fn of_desktop(sent: Option<String>, known: Option<&MainKeyboard>) -> Result<Self> {
        let context = Context::new(CONTEXT_NO_FLAGS);
        let own = sent.filter(|text| !text.contains(MARK)).and_then(|text| {
            Keymap::new_from_string(&context, text, KEYMAP_FORMAT_TEXT_V1, COMPILE_NO_FLAGS)
        });
        let keymap = own
            .or_else(|| known.and_then(|k| named(&context, k)))
            // The system's default, which the environment may set.
            .or_else(|| named(&context, &MainKeyboard::default()))
            .ok_or_else(|| {
                Error::Failed(
                    "There are no keyboard layouts on this PC. Install the package \
                     xkeyboard-config."
                        .into(),
                )
            })?;
        let group = known.and_then(|known| place(&keymap, &known.active));
        let group = group.unwrap_or(0);
        Ok(Self::new(keymap, group))
    }

    fn new(keymap: Keymap, group: u32) -> Self {
        Self {
            text: keymap.get_as_string(KEYMAP_FORMAT_TEXT_V1),
            letters: letters(&keymap, group),
            keymap,
            group,
        }
    }

    /// Takes another of its languages into use. False when it has no such one
    /// or has it in use already.
    pub fn switch(&mut self, language: &str) -> bool {
        let Some(group) = place(&self.keymap, language).filter(|group| *group != self.group) else {
            return false;
        };
        self.group = group;
        self.letters = letters(&self.keymap, group);
        true
    }

    pub fn press(&self, letter: char) -> Option<Press> {
        self.letters.get(&letter).copied()
    }
}

fn place(keymap: &Keymap, language: &str) -> Option<u32> {
    (0..keymap.num_layouts()).find(|at| keymap.layout_get_name(*at) == language)
}

fn named(context: &Context, keyboard: &MainKeyboard) -> Option<Keymap> {
    let options = Some(keyboard.options.clone()).filter(|options| !options.is_empty());
    Keymap::new_from_names(
        context,
        &keyboard.rules,
        &keyboard.model,
        &keyboard.layout,
        &keyboard.variant,
        options,
        COMPILE_NO_FLAGS,
    )
}

/// Reads the layout the desktop shares with every program. Other programs
/// share the file and its position too, so that isn't used.
pub fn read(file: OwnedFd, size: u32) -> Option<String> {
    if size > LARGEST {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    File::from(file).read_exact_at(&mut bytes, 0).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    Some(text.trim_end_matches('\0').to_owned())
}

/// Every letter the layout can type, and the easiest way to.
fn letters(keymap: &Keymap, group: u32) -> HashMap<char, Press> {
    let mut found = HashMap::new();
    let groups = keymap.num_layouts();
    // The language in use first.
    for step in 0..groups {
        let layout = (group + step) % groups;
        for level in 0..4 {
            for key in LETTER_KEYS.iter().cloned().flatten().chain([SPACE]) {
                let place = Keycode::new(key + OFFSET);
                // Keys that are the same in every language have only one.
                let Some(own) = layout.checked_rem(keymap.num_layouts_for_key(place)) else {
                    continue;
                };
                let [symbol] = keymap.key_get_syms_by_level(place, own, level) else {
                    continue;
                };
                let Some(letter) =
                    char::from_u32(keysym_to_utf32(*symbol)).filter(|letter| !letter.is_control())
                else {
                    continue;
                };
                let mut masks = [0; 16];
                let count = keymap.key_get_mods_for_level(place, own, level, &mut masks);
                let easiest = masks[..count]
                    .iter()
                    .min_by_key(|mask| (mask.count_ones(), **mask));
                if let Some(modifiers) = easiest {
                    found.entry(letter).or_insert(Press {
                        key,
                        modifiers: *modifiers,
                        group: layout,
                    });
                }
            }
        }
    }
    for (letter, key) in [('\n', ENTER), ('\t', TAB)] {
        found.insert(
            letter,
            Press {
                key,
                modifiers: 0,
                group,
            },
        );
    }
    found
}

/// A layout with one letter on each key and nothing else, for letters the
/// person's own doesn't have.
pub struct MadeUp {
    pub text: String,
    keys: HashMap<char, u32>,
}

impl MadeUp {
    /// `wanted` in the order they should get keys. Those that find no free
    /// key are left out. `held` are keys that are down now.
    pub fn new(wanted: impl Iterator<Item = char>, held: impl Fn(u32) -> bool) -> Result<Self> {
        let mut free = LETTER_KEYS
            .iter()
            .cloned()
            .flatten()
            .filter(|key| !held(*key));
        let mut keys = HashMap::new();
        // These have keys of their own and follow most words.
        for letter in [' ', '\n', '\t'].into_iter().chain(wanted) {
            let key = match letter {
                _ if keys.contains_key(&letter) => continue,
                '\n' => Some(ENTER).filter(|key| !held(*key)),
                '\t' => Some(TAB).filter(|key| !held(*key)),
                ' ' => Some(SPACE).filter(|key| !held(*key)),
                _ => free.next(),
            };
            if let Some(key) = key {
                keys.insert(letter, key);
            }
        }
        let failed = || Error::Failed("These letters can't be typed on this PC.".into());
        let source = source(&keys).map_err(|_| failed())?;
        let context = Context::new(CONTEXT_NO_FLAGS);
        // Compiled here and written out again whole, so that nothing depends
        // on the files the desktop has.
        let keymap =
            Keymap::new_from_string(&context, source, KEYMAP_FORMAT_TEXT_V1, COMPILE_NO_FLAGS)
                .ok_or_else(failed)?;
        Ok(Self {
            text: keymap.get_as_string(KEYMAP_FORMAT_TEXT_V1),
            keys,
        })
    }

    pub fn key(&self, letter: char) -> Option<u32> {
        self.keys.get(&letter).copied()
    }

    pub fn keys(&self) -> impl Iterator<Item = u32> {
        self.keys.values().copied()
    }

    pub fn letters(&self) -> impl Iterator<Item = char> {
        self.keys.keys().copied()
    }
}

fn source(keys: &HashMap<char, u32>) -> Result<String, std::fmt::Error> {
    let mut text = format!("xkb_keymap {{\nxkb_keycodes \"{MARK}\" {{\n");
    writeln!(text, "minimum = {OFFSET};\nmaximum = {LAST_KEY};")?;
    for key in keys.values() {
        writeln!(text, "<K{key}> = {};", key + OFFSET)?;
    }
    text.push_str("};\nxkb_types { include \"complete\" };\n");
    text.push_str("xkb_compatibility { include \"complete\" };\nxkb_symbols {\n");
    for (letter, key) in keys {
        let symbol = match letter {
            '\n' => "Return".to_owned(),
            '\t' => "Tab".to_owned(),
            letter => format!("U{:04X}", u32::from(*letter)),
        };
        writeln!(text, "key <K{key}> {{ [ {symbol} ] }};")?;
    }
    text.push_str("};\n};\n");
    Ok(text)
}

#[cfg(test)]
#[path = "keymap_tests.rs"]
mod tests;
