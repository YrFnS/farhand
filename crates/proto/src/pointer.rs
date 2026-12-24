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
