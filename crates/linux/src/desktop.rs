use std::sync::Arc;

use farhand_platform::Result;
use farhand_proto::Screen;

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

    pub fn open_input(&self) -> Result<LinuxInput> {
        LinuxInput::open(&self.place, self.names.clone())
    }
}
