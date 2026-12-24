//! Keeps this PC awake while farhand does something for someone. The part
//! that captures the screen keeps that one lit by itself, on its own thread.

use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    SetThreadExecutionState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Awake {
    /// Windows sleeps when the person's settings say so.
    No,
    /// The PC stays on, for a session or a file.
    Pc,
    /// The screen does too: someone looks at another device on it, and may
    /// touch nothing for a long while.
    Screen,
}

impl Awake {
    pub fn when(looks: bool, works: bool) -> Self {
        match (looks, works) {
            (true, _) => Self::Screen,
            (false, true) => Self::Pc,
            (false, false) => Self::No,
        }
    }

    /// Always call it on the windows' thread: Windows counts the wish by
    /// thread, and forgets it when that one ends. Gives what was wished for
    /// before.
    pub fn wish(self) -> EXECUTION_STATE {
        let state = match self {
            Self::No => ES_CONTINUOUS,
            Self::Pc => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
            Self::Screen => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
        };
        // SAFETY: takes flags.
        unsafe { SetThreadExecutionState(state) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_told_what_is_needed_and_when_nothing_is() {
        assert_eq!(Awake::when(false, false), Awake::No);
        assert_eq!(Awake::when(false, true), Awake::Pc);
        assert_eq!(Awake::when(true, false), Awake::Screen);
        Awake::Screen.wish();
        assert!(Awake::Pc.wish().contains(ES_DISPLAY_REQUIRED));
        let before = Awake::No.wish();
        assert!(before.contains(ES_SYSTEM_REQUIRED) && !before.contains(ES_DISPLAY_REQUIRED));
        assert_eq!(Awake::No.wish(), ES_CONTINUOUS);
    }
}
