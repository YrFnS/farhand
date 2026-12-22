//! Which names may travel. The rules are the strictest of all the systems
//! and the same everywhere, so a file that one device takes, all take.

use std::ffi::OsStr;

use super::partial::PRIVATE_FOLDER;

/// ext4's and Android's limit, in bytes. Windows counts UTF-16 units, of
/// which a name never has more than bytes.
pub(super) const MAX_NAME: usize = 255;
/// Of a whole path under the download folder.
pub(super) const MAX_PATH: usize = 2048;
pub(super) const MAX_PARTS: usize = 64;

/// Longer endings are taken for part of the name.
const MAX_ENDING: usize = 32;

/// Names Windows gives to devices, whatever ending follows them.
const RESERVED: [&str; 7] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"];

/// A path from another device, every part of which was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SafePath {
    pub(super) folders: Vec<String>,
    pub(super) name: String,
}

impl SafePath {
    /// The error says what is wrong, for people.
    pub(super) fn parse(path: &str) -> Result<Self, &'static str> {
        if path.len() > MAX_PATH {
            return Err("its path is too long");
        }
        let mut folders: Vec<String> = Vec::new();
        for part in path.split('/') {
            if folders.len() == MAX_PARTS {
                return Err("it is in too many folders");
            }
            if let Some(flaw) = flaw(part) {
                return Err(flaw);
            }
            folders.push(part.to_owned());
        }
        // `split` gives at least one part.
        let name = folders.pop().ok_or("it has no name")?;
        if is_private(folders.first().unwrap_or(&name)) {
            return Err("its folder is farhand's own");
        }
        Ok(Self { folders, name })
    }
}

/// What keeps `name` from being used on every system.
fn flaw(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("a part of its path is empty")
    } else if name.len() > MAX_NAME {
        Some("its name is too long")
    } else if name == "." || name == ".." {
        Some("its path leads somewhere else")
    } else if name.chars().any(is_bad) {
        Some("its name has characters that not every system allows")
    } else if name.ends_with(['.', ' ']) {
        Some("its name ends in a dot or a space")
    } else if is_reserved(name) {
        Some("Windows keeps its name for devices")
    } else {
        None
    }
}

/// `:` also names drives and hidden streams on Windows, and `\` is a
/// separator there. The last two groups turn the letters after them around,
/// so that a program's name shows as a picture's. The plain direction marks
/// can't do that, and Arabic and Hebrew names may need them.
fn is_bad(c: char) -> bool {
    c.is_control()
        || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    if RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return true;
    }
    let mut chars = stem.chars();
    let port: String = chars.by_ref().take(3).collect();
    // Windows also takes the raised digits for numbers.
    let number = matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³'));
    number
        && chars.next().is_none()
        && (port.eq_ignore_ascii_case("COM") || port.eq_ignore_ascii_case("LPT"))
}

/// Only ASCII letters count: some file systems see no difference in case, or
/// pass over invisible characters.
pub(super) fn is_private(name: &str) -> bool {
    let plain: String = name.chars().filter(char::is_ascii).collect();
    plain.eq_ignore_ascii_case(PRIVATE_FOLDER)
}

/// The nearest name that may travel. Linux allows "10:30?.png"; a phone and
/// Windows don't.
pub(super) fn clean(name: &OsStr) -> String {
    let name: String = name
        .to_string_lossy()
        .chars()
        .map(|c| if is_bad(c) || c == '\u{FFFD}' { '_' } else { c })
        .collect();
    let mut name = name.trim_end_matches(['.', ' ']).to_owned();
    if name.is_empty() || is_reserved(&name) || is_private(&name) {
        name.insert(0, '_');
    }
    if name.len() > MAX_NAME {
        let (stem, ending) = split(&name);
        let stem = cut(stem, MAX_NAME - ending.len());
        name = format!("{stem}{ending}");
        name.truncate(name.trim_end_matches(['.', ' ']).len());
    }
    name
}

/// "photo.jpg", then "photo (1).jpg", "photo (2).jpg" and so on.
pub(super) fn numbered(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_owned();
    }
    let (stem, ending) = split(name);
    let end = format!(" ({n}){ending}");
    format!("{}{end}", cut(stem, MAX_NAME - end.len()))
}

/// The name and its ending with the dot. ".profile" has none.
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= MAX_ENDING => name.split_at(at),
        _ => (name, ""),
    }
}

/// The start of `text` in at most `most` bytes, never half a character.
fn cut(text: &str, most: usize) -> &str {
    &text[..text.floor_char_boundary(most)]
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
