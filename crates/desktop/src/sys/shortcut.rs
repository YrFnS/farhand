//! Windows' numbers for keys: the stop key as a person writes it, and the
//! keys the system takes for itself.

use farhand_proto::Key;

pub const ALT: u32 = 1;
pub const CONTROL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

/// "Ctrl+Alt+Shift+Escape" as `RegisterHotKey` wants it: the modifiers and
/// the key.
pub fn parse(text: &str) -> Result<(u32, u32), String> {
    let mut modifiers = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        let word = part.to_ascii_lowercase();
        match word.as_str() {
            "ctrl" | "control" => modifiers |= CONTROL,
            "alt" => modifiers |= ALT,
            "shift" => modifiers |= SHIFT,
            "win" | "windows" | "super" => modifiers |= WIN,
            _ => {
                let code = named(&word)
                    .ok_or_else(|| format!("farhand doesn't know the key \"{part}\"."))?;
                if key.replace(code).is_some() {
                    return Err(
                        "The stop key can have one key beside Ctrl, Alt, Shift and Win.".into(),
                    );
                }
            }
        }
    }
    let key = key.ok_or("The stop key needs a key beside Ctrl, Alt, Shift and Win.")?;
    // A key alone would be lost for everything else.
    if modifiers & !SHIFT == 0 {
        return Err("The stop key needs Ctrl, Alt or Win with it.".into());
    }
    Ok((modifiers, key))
}

fn named(word: &str) -> Option<u32> {
    let mut letters = word.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        // Letters and digits have their own capital's number.
        return letter
            .is_ascii_alphanumeric()
            .then(|| u32::from(letter.to_ascii_uppercase()));
    }
    if let Some(n) = word.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    match word {
        "escape" | "esc" => Some(0x1B),
        "space" => Some(0x20),
        "pause" | "break" => Some(0x13),
        "end" => Some(0x23),
        "home" => Some(0x24),
        "insert" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "backspace" => Some(0x08),
        _ => None,
    }
}

/// Whether this press makes the stop key. It has to work in a viewer too, so
/// nothing may take it on its way.
pub fn is_stop(stop: (u32, u32), code: u32, held: u32) -> bool {
    stop == (held, code)
}

/// The key, when Windows would act on it itself instead of giving it to the
/// window.
pub fn system_key(code: u32, alt: bool, control: bool) -> Option<Key> {
    match code {
        0x5B => Some(Key::META_LEFT),
        0x5C => Some(Key::META_RIGHT),
        0x2C => Some(Key::PRINT_SCREEN),
        0x09 if alt => Some(Key::TAB),
        0x1B if alt || control => Some(Key::ESCAPE),
        0x20 if alt => Some(Key::SPACE),
        0x73 if alt => Some(Key::F4),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_keys_are_read_as_people_write_them() {
        assert_eq!(
            parse("Ctrl+Alt+Shift+Escape"),
            Ok((CONTROL | ALT | SHIFT, 0x1B))
        );
        assert_eq!(parse("win + f12"), Ok((WIN, 0x7B)));
        assert_eq!(parse("ctrl+q"), Ok((CONTROL, 0x51)));
        for wrong in [
            "",
            "Escape",
            "Shift+A",
            "Ctrl",
            "Ctrl+A+B",
            "Ctrl+Nope",
            "Ctrl+F25",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
        let usual = crate::prefs::Prefs::default().stop_key;
        assert!(parse(&usual).is_ok());
    }

    #[test]
    fn the_stop_key_is_told_from_a_system_key() {
        let stop = parse("Ctrl+Alt+Shift+Escape").unwrap();
        assert!(is_stop(stop, 0x1B, CONTROL | ALT | SHIFT));
        // Without all of them it is the system's, and goes to the viewer.
        assert!(!is_stop(stop, 0x1B, CONTROL | SHIFT));
        assert!(!is_stop(stop, 0x09, CONTROL | ALT | SHIFT));
    }

    #[test]
    fn only_the_systems_own_keys_are_taken() {
        assert_eq!(system_key(0x5B, false, false), Some(Key::META_LEFT));
        assert_eq!(system_key(0x09, true, false), Some(Key::TAB));
        assert_eq!(system_key(0x09, false, false), None);
        assert_eq!(system_key(0x1B, false, true), Some(Key::ESCAPE));
        assert_eq!(system_key(0x41, true, true), None);
    }
}
