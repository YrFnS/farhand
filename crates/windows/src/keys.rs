//! From a key's place on a USB keyboard to what `SendInput` calls it.

use farhand_proto::Key;

/// A key as Windows knows it: the number an old PC keyboard sent for the
/// same place, and whether an 0xE0 went before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub scan: u16,
    pub extended: bool,
    /// The virtual-key code, only where Windows can't tell the key by its
    /// place. Everywhere else 0, and the keyboard layout decides.
    pub code: u16,
}

const VK_PAUSE: u16 = 0x13;
const VK_NUMLOCK: u16 = 0x90;

const fn plain(scan: u16) -> Option<Stroke> {
    Some(Stroke {
        scan,
        extended: false,
        code: 0,
    })
}

const fn extended(scan: u16) -> Option<Stroke> {
    Some(Stroke {
        scan,
        extended: true,
        code: 0,
    })
}

/// `None` for a key that farhand has no name for.
pub const fn stroke(key: Key) -> Option<Stroke> {
    match key {
        Key::A => plain(0x1E),
        Key::B => plain(0x30),
        Key::C => plain(0x2E),
        Key::D => plain(0x20),
        Key::E => plain(0x12),
        Key::F => plain(0x21),
        Key::G => plain(0x22),
        Key::H => plain(0x23),
        Key::I => plain(0x17),
        Key::J => plain(0x24),
        Key::K => plain(0x25),
        Key::L => plain(0x26),
        Key::M => plain(0x32),
        Key::N => plain(0x31),
        Key::O => plain(0x18),
        Key::P => plain(0x19),
        Key::Q => plain(0x10),
        Key::R => plain(0x13),
        Key::S => plain(0x1F),
        Key::T => plain(0x14),
        Key::U => plain(0x16),
        Key::V => plain(0x2F),
        Key::W => plain(0x11),
        Key::X => plain(0x2D),
        Key::Y => plain(0x15),
        Key::Z => plain(0x2C),
        // 1 to 9, then 0, stand in one row in both tables.
        Key(usage @ 0x1E..=0x27) => plain(usage - 0x1E + 0x02),
        Key::ENTER => plain(0x1C),
        Key::ESCAPE => plain(0x01),
        Key::BACKSPACE => plain(0x0E),
        Key::TAB => plain(0x0F),
        Key::SPACE => plain(0x39),
        Key::MINUS => plain(0x0C),
        Key::EQUAL => plain(0x0D),
        Key::BRACKET_LEFT => plain(0x1A),
        Key::BRACKET_RIGHT => plain(0x1B),
        Key::BACKSLASH => plain(0x2B),
        Key::SEMICOLON => plain(0x27),
        Key::QUOTE => plain(0x28),
        Key::BACKQUOTE => plain(0x29),
        Key::COMMA => plain(0x33),
        Key::PERIOD => plain(0x34),
        Key::SLASH => plain(0x35),
        Key::CAPS_LOCK => plain(0x3A),
        // F1 to F10 stand in one row too. F11 and F12 came later.
        Key(usage @ 0x3A..=0x43) => plain(usage - 0x3A + 0x3B),
        Key::F11 => plain(0x57),
        Key::F12 => plain(0x58),
        Key::PRINT_SCREEN => extended(0x37),
        Key::SCROLL_LOCK => plain(0x46),
        // Pause sent a sequence of its own, and Num Lock the end of it.
        // Windows reads 0x45 as Num Lock with either flag, so these two go
        // by their codes, with the numbers programs see from real keys.
        Key::PAUSE => Some(Stroke {
            scan: 0x45,
            extended: false,
            code: VK_PAUSE,
        }),
        Key::NUM_LOCK => Some(Stroke {
            scan: 0x45,
            extended: true,
            code: VK_NUMLOCK,
        }),
        Key::INSERT => extended(0x52),
        Key::HOME => extended(0x47),
        Key::PAGE_UP => extended(0x49),
        Key::DELETE => extended(0x53),
        Key::END => extended(0x4F),
        Key::PAGE_DOWN => extended(0x51),
        Key::ARROW_RIGHT => extended(0x4D),
        Key::ARROW_LEFT => extended(0x4B),
        Key::ARROW_DOWN => extended(0x50),
        Key::ARROW_UP => extended(0x48),
        Key::NUMPAD_DIVIDE => extended(0x35),
        Key::NUMPAD_MULTIPLY => plain(0x37),
        Key::NUMPAD_SUBTRACT => plain(0x4A),
        Key::NUMPAD_ADD => plain(0x4E),
        Key::NUMPAD_ENTER => extended(0x1C),
        Key::NUMPAD_1 => plain(0x4F),
        Key::NUMPAD_2 => plain(0x50),
        Key::NUMPAD_3 => plain(0x51),
        Key::NUMPAD_4 => plain(0x4B),
        Key::NUMPAD_5 => plain(0x4C),
        Key::NUMPAD_6 => plain(0x4D),
        Key::NUMPAD_7 => plain(0x47),
        Key::NUMPAD_8 => plain(0x48),
        Key::NUMPAD_9 => plain(0x49),
        Key::NUMPAD_0 => plain(0x52),
        Key::NUMPAD_DECIMAL => plain(0x53),
        Key::INTL_BACKSLASH => plain(0x56),
        Key::CONTEXT_MENU => extended(0x5D),
        Key::CONTROL_LEFT => plain(0x1D),
        Key::SHIFT_LEFT => plain(0x2A),
        Key::ALT_LEFT => plain(0x38),
        Key::META_LEFT => extended(0x5B),
        Key::CONTROL_RIGHT => extended(0x1D),
        Key::SHIFT_RIGHT => plain(0x36),
        Key::ALT_RIGHT => extended(0x38),
        Key::META_RIGHT => extended(0x5C),
        Key(_) => None,
    }
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
