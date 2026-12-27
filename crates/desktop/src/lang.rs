//! What farhand says, in the person's own language. English stands in the
//! code, and `lang/<language>/LC_MESSAGES/farhand-desktop.po` has the rest,
//! which the windows' own texts (`@tr`) come from too.
//!
//! What the core and the system give as a reason stays English, and so does
//! what farhand prints on a terminal.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::prefs::Language;

const ARABIC: &str = include_str!("../lang/ar/LC_MESSAGES/farhand-desktop.po");

static IS_ARABIC: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PLAIN: Cell<bool> = const { Cell::new(false) };
}

/// For a terminal. Few of them can write Arabic, and scripts read there.
pub fn in_english<T>(make: impl FnOnce() -> T) -> T {
    PLAIN.set(true);
    let made = make();
    PLAIN.set(false);
    made
}

fn speaks_arabic() -> bool {
    IS_ARABIC.load(Ordering::Relaxed) && !PLAIN.get()
}

/// For the windows that are open too. What they were told in words has to be
/// said again.
pub fn choose(language: Language) {
    let arabic = match language {
        Language::Arabic => true,
        Language::English => false,
        Language::System => is_arabic(&system()),
    };
    IS_ARABIC.store(arabic, Ordering::Relaxed);
    tell_windows();
}

/// Slint learns which languages there are with the first window, and picks
/// the system's then. So this comes after making any.
pub fn tell_windows() {
    let arabic = IS_ARABIC.load(Ordering::Relaxed);
    // An error only says that there was no window yet.
    _ = slint::select_bundled_translation(if arabic { "ar" } else { "en" });
}

fn is_arabic(locale: &str) -> bool {
    locale == "ar" || locale.starts_with("ar_") || locale.starts_with("ar-")
}

/// The language of messages, as POSIX has it.
#[cfg(target_os = "linux")]
fn system() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

/// The language of Windows' own windows, which the one for dates and numbers
/// may differ from.
#[cfg(windows)]
fn system() -> String {
    // SAFETY: takes nothing and gives a number.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    // The lower ten bits are the language, and 1 is Arabic, of any country.
    String::from(if id & 0x3FF == 1 { "ar" } else { "" })
}

/// A text, with `{name}` for each value in it. `|` parts the one for a single
/// thing from the one for more, and the number comes first:
///
/// ```ignore
/// tr!("{name} is paired", name = device.name);
/// tr!("{n} minute ago" | "{n} minutes ago", minutes);
/// ```
macro_rules! tr {
    ($text:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::lang::say($text, &[$((stringify!($name), &$value)),*])
    };
    ($one:literal | $more:literal, $n:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::lang::count($one, $more, $n, &[$((stringify!($name), &$value)),*])
    };
}
pub(crate) use tr;

type Values<'a> = &'a [(&'a str, &'a dyn Display)];

pub fn say(text: &'static str, values: Values<'_>) -> String {
    let text = speaks_arabic()
        .then(|| in_arabic(text, 0))
        .flatten()
        .unwrap_or(text);
    fill(text, values)
}

pub fn count(one: &'static str, more: &'static str, n: u64, values: Values<'_>) -> String {
    let text = speaks_arabic().then(|| in_arabic(one, form(n))).flatten();
    let text = text.unwrap_or(if n == 1 { one } else { more });
    fill(&text.replace("{n}", &n.to_string()), values)
}

/// A value may hold braces itself, as a name can, so each place is filled
/// once and not looked at again.
fn fill(text: &str, values: Values<'_>) -> String {
    let mut said = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        said.push_str(before);
        let value = after.split_once('}').and_then(|(name, after)| {
            let (_, value) = values.iter().find(|(known, _)| *known == name)?;
            Some((value, after))
        });
        if let Some((value, after)) = value {
            said.push_str(&value.to_string());
            rest = after;
        } else {
            said.push('{');
            rest = after;
        }
    }
    said + rest
}

/// Which of Arabic's six forms goes with a number, in the file's order.
fn form(n: u64) -> usize {
    match (n, n % 100) {
        (0..=2, _) => n as usize,
        (_, 3..=10) => 3,
        (_, 11..=99) => 4,
        _ => 5,
    }
}

fn in_arabic(text: &str, form: usize) -> Option<&'static str> {
    static KNOWN: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| read(ARABIC));
    known.get(text)?.get(form).map(String::as_str)
}

/// The texts of a `.po` file: the English one, and its translations.
fn read(file: &str) -> HashMap<String, Vec<String>> {
    let mut texts = HashMap::new();
    let mut english = String::new();
    let mut said: Vec<String> = Vec::new();
    // Which of them a line without a word in front goes on.
    let mut in_english = true;
    for line in file.lines() {
        let Some((word, text)) = line.split_once('"') else {
            continue;
        };
        if word.starts_with('#') {
            continue;
        }
        let text = plain(text.strip_suffix('"').unwrap_or(text));
        match word.trim() {
            "msgid" => {
                texts.insert(std::mem::take(&mut english), std::mem::take(&mut said));
                (english, in_english) = (text, true);
            }
            // The form for one thing names them all.
            "msgid_plural" => {}
            "" if in_english => english.push_str(&text),
            "" => {
                if let Some(last) = said.last_mut() {
                    last.push_str(&text);
                }
            }
            _ => {
                said.push(text);
                in_english = false;
            }
        }
    }
    texts.insert(english, said);
    texts
}

fn plain(text: &str) -> String {
    text.replace("\\n", "\n")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

#[cfg(test)]
#[path = "lang_tests.rs"]
mod tests;
