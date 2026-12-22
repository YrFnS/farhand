use std::sync::Arc;

use farhand_platform::{CaptureOptions, Result};
use farhand_proto::Screen;

use crate::capture::Capture;
use crate::input::LinuxInput;
use crate::outputs::Names;
use crate::place::Place;
use crate::screens;

/// The desktop this program runs in.
pub struct LinuxDesktop {
    place: Place,
    names: Arc<Names>,
}

impl LinuxDesktop {
    /// Finds the desktop. The error says what to do when there is none.
    pub fn new() -> Result<Self> {
        Ok(Self::at(Place::from_env()?))
    }

    pub(crate) fn at(place: Place) -> Self {
        Self {
            place,
            names: Arc::default(),
        }
    }

    /// Every screen that is on. The primary one is where the person works.
    pub fn screens(&self) -> Result<Vec<Screen>> {
        screens::list(&self.place, &self.names)
    }

    /// Pictures come on the graphics card where the desktop and the card
    /// allow it. `memory_only` asks for main memory, for an encoder that
    /// can't take the others.
    pub fn open_capture(&self, options: &CaptureOptions, memory_only: bool) -> Result<Capture> {
        Capture::open(&self.place, &self.names, options, memory_only)
    }

    pub fn open_input(&self) -> Result<LinuxInput> {
        LinuxInput::open(&self.place, self.names.clone())
    }
}
