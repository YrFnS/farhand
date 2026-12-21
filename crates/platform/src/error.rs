/// Why the system wouldn't. The text is for people and ends up on a screen,
/// so it says what to do where there is something to do.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// This system, or this build, has no way to do it.
    #[error("{0}")]
    Unsupported(String),
    /// The system has a permission or a switch for this, and it is off.
    #[error("{0}")]
    NotAllowed(String),
    /// It worked and stopped: a monitor was unplugged, a desktop switched, a
    /// driver restarted. Opening it again may work.
    #[error("{0}")]
    Lost(String),
    #[error("{0}")]
    Failed(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
