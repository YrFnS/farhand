use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Error, Result};

/// Locks a mutex, also after another thread panicked with it. Everything the
/// core keeps under one is replaced whole, never left half-changed.
pub(crate) fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Seconds since 1970.
pub(crate) fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Bytes from the system's random source, for keys and secrets.
pub(crate) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::Network(format!("the system gave no random numbers: {error}")))?;
    Ok(bytes)
}

/// The longest name a device may show.
pub(crate) const MAX_NAME: usize = 64;

/// A name another device gave itself, made safe to show: one line, short,
/// and never empty.
pub(crate) fn clean_name(name: &str) -> String {
    let clean = clean_line(name, MAX_NAME);
    let clean = clean.trim();
    if clean.chars().all(is_invisible) {
        String::from("unnamed device")
    } else {
        String::from(clean)
    }
}

/// Text from elsewhere as one line of at most `most` letters, which show in
/// the order they have.
pub(crate) fn clean_line(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_direction_mark(*c))
        .take(most)
        .collect()
}

/// They have their place inside a name, but alone they are none.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{AD}' | '\u{34F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180E}'
        | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2064}' | '\u{2800}' | '\u{3164}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
    )
}

/// Characters that make the text around them show in another order.
fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod tests;
