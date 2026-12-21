use serde::{Deserialize, Serialize};

use crate::{Key, ScreenId};

/// One thing a hand did. Places are fractions of the screen, from 0 at the
/// left or top to 1 at the right or bottom, so neither side needs the other's
/// resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputEvent {
    PointerTo {
        screen: ScreenId,
        x: f32,
        y: f32,
    },
    /// Trackpad mode, in the host's pixels.
    PointerBy {
        dx: f32,
        dy: f32,
    },
    Button {
        button: PointerButton,
        down: bool,
    },
    /// In notches of a wheel. Positive is right and down.
    Scroll {
        dx: f32,
        dy: f32,
    },
    Touch {
        id: u8,
        phase: TouchPhase,
        screen: ScreenId,
        x: f32,
        y: f32,
    },
    /// A place on a keyboard, not a letter.
    Key {
        key: Key,
        down: bool,
    },
    /// Finished text from a phone keyboard, in any language.
    Text(String),
    /// Android's own buttons. Other hosts use the nearest thing they have, or
    /// nothing.
    System(SystemKey),
    /// Let go of every key, button and finger. The host also does this by
    /// itself when a session ends.
    ReleaseAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemKey {
    Back,
    Home,
    Recents,
    Notifications,
    QuickSettings,
    Power,
    /// Turn the screen on, without toggling it.
    Wake,
    Lock,
    VolumeUp,
    VolumeDown,
    Mute,
    /// Ctrl+Alt+Del on Windows, which only the service can send.
    SecureAttention,
}
