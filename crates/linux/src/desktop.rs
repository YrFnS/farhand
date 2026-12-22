use std::sync::{Arc, Mutex, PoisonError};

use farhand_platform::{CaptureOptions, Result};
use farhand_proto::Screen;

use crate::banner::{Banner, OnBanner};
use crate::capture::Capture;
use crate::clipboard::LinuxClipboard;
use crate::input::LinuxInput;
use crate::outputs::Names;
use crate::place::Place;
use crate::screens;
use crate::sound::PipeWireSound;

/// The desktop this program runs in.
pub struct LinuxDesktop {
    place: Place,
    names: Arc<Names>,
    clipboard: Mutex<Option<Arc<LinuxClipboard>>>,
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
            clipboard: Mutex::new(None),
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

    pub fn open_sound(&self) -> Result<PipeWireSound> {
        PipeWireSound::open(&self.place)
    }

    /// A strip above all windows. `Unsupported` where the desktop has no
    /// place for one.
    pub fn open_banner(&self, name: &str, on_event: OnBanner) -> Result<Banner> {
        Banner::open(&self.place, name, on_event)
    }

    /// The same one each time, unless the desktop closed it.
    pub fn clipboard(&self) -> Result<Arc<LinuxClipboard>> {
        let mut known = self
            .clipboard
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(clipboard) = known.as_ref().filter(|clipboard| clipboard.is_open()) {
            return Ok(clipboard.clone());
        }
        let new = Arc::new(LinuxClipboard::open(&self.place)?);
        *known = Some(new.clone());
        Ok(new)
    }
}
