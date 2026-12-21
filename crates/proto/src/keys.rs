use serde::{Deserialize, Serialize};

/// A key by its place on the keyboard: the usage number that USB keyboards
/// send (HID usage page 7). Every system has a table from these to its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Key(pub u16);

macro_rules! keys {
    ($($name:ident = $usage:literal),* $(,)?) => {
        impl Key {
            $(pub const $name: Self = Self($usage);)*

            /// Every key with a name, so a platform's table can be tested
            /// for gaps.
            pub const NAMED: &'static [(&'static str, Self)] =
                &[$((stringify!($name), Self($usage))),*];
        }
    };
}

keys! {
    A = 0x04, B = 0x05, C = 0x06, D = 0x07, E = 0x08, F = 0x09, G = 0x0A,
    H = 0x0B, I = 0x0C, J = 0x0D, K = 0x0E, L = 0x0F, M = 0x10, N = 0x11,
    O = 0x12, P = 0x13, Q = 0x14, R = 0x15, S = 0x16, T = 0x17, U = 0x18,
    V = 0x19, W = 0x1A, X = 0x1B, Y = 0x1C, Z = 0x1D,
    DIGIT_1 = 0x1E, DIGIT_2 = 0x1F, DIGIT_3 = 0x20, DIGIT_4 = 0x21,
    DIGIT_5 = 0x22, DIGIT_6 = 0x23, DIGIT_7 = 0x24, DIGIT_8 = 0x25,
    DIGIT_9 = 0x26, DIGIT_0 = 0x27,
    ENTER = 0x28, ESCAPE = 0x29, BACKSPACE = 0x2A, TAB = 0x2B, SPACE = 0x2C,
    MINUS = 0x2D, EQUAL = 0x2E, BRACKET_LEFT = 0x2F, BRACKET_RIGHT = 0x30,
    BACKSLASH = 0x31, SEMICOLON = 0x33, QUOTE = 0x34, BACKQUOTE = 0x35,
    COMMA = 0x36, PERIOD = 0x37, SLASH = 0x38, CAPS_LOCK = 0x39,
    F1 = 0x3A, F2 = 0x3B, F3 = 0x3C, F4 = 0x3D, F5 = 0x3E, F6 = 0x3F,
    F7 = 0x40, F8 = 0x41, F9 = 0x42, F10 = 0x43, F11 = 0x44, F12 = 0x45,
    PRINT_SCREEN = 0x46, SCROLL_LOCK = 0x47, PAUSE = 0x48, INSERT = 0x49,
    HOME = 0x4A, PAGE_UP = 0x4B, DELETE = 0x4C, END = 0x4D, PAGE_DOWN = 0x4E,
    ARROW_RIGHT = 0x4F, ARROW_LEFT = 0x50, ARROW_DOWN = 0x51, ARROW_UP = 0x52,
    NUM_LOCK = 0x53, NUMPAD_DIVIDE = 0x54, NUMPAD_MULTIPLY = 0x55,
    NUMPAD_SUBTRACT = 0x56, NUMPAD_ADD = 0x57, NUMPAD_ENTER = 0x58,
    NUMPAD_1 = 0x59, NUMPAD_2 = 0x5A, NUMPAD_3 = 0x5B, NUMPAD_4 = 0x5C,
    NUMPAD_5 = 0x5D, NUMPAD_6 = 0x5E, NUMPAD_7 = 0x5F, NUMPAD_8 = 0x60,
    NUMPAD_9 = 0x61, NUMPAD_0 = 0x62, NUMPAD_DECIMAL = 0x63,
    INTL_BACKSLASH = 0x64, CONTEXT_MENU = 0x65,
    CONTROL_LEFT = 0xE0, SHIFT_LEFT = 0xE1, ALT_LEFT = 0xE2, META_LEFT = 0xE3,
    CONTROL_RIGHT = 0xE4, SHIFT_RIGHT = 0xE5, ALT_RIGHT = 0xE6, META_RIGHT = 0xE7,
}
