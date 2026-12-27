use serde::{Deserialize, Serialize};

/// What a PC's pointer looks like, for a viewer that draws it itself. These
/// are the ones that every system has a picture of its own for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PointerLook {
    /// Also for a picture that a program made just for itself.
    #[default]
    Arrow,
    /// A program hides it, as games and films do.
    Hidden,
    Text,
    Hand,
    Cross,
    /// Something can be moved any way.
    Move,
    /// An edge can be moved left and right.
    LeftRight,
    UpDown,
    /// The corners at the top left and the bottom right.
    Falling,
    /// The other two.
    Rising,
    Forbidden,
    Wait,
    /// Something starts, and the pointer still works.
    Busy,
    Help,
}

/// A picture of a PC's pointer, from a system that shows it but doesn't say
/// which of those it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerPicture {
    pub width: u8,
    pub height: u8,
    /// The pixel it points with, from the top left corner.
    pub hot: (u8, u8),
    /// How large things are on the screen it is from, in percent, so that it
    /// can be drawn as large as any other thing here.
    pub scale: u16,
    /// Red, green, blue and how solid it is, row after row.
    pub rgba: Vec<u8>,
}

impl PointerPicture {
    /// The longest side. A whole picture then fits in one message.
    pub const MOST: u8 = 96;

    /// Whether the numbers fit each other. One from the network may say
    /// anything.
    pub fn is_sound(&self) -> bool {
        let sides = 1..=Self::MOST;
        sides.contains(&self.width)
            && sides.contains(&self.height)
            && self.hot.0 < self.width
            && self.hot.1 < self.height
            && (25..=1000).contains(&self.scale)
            && self.rgba.len() == usize::from(self.width) * usize::from(self.height) * 4
    }
}
