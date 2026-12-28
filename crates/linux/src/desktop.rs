use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use farhand_platform::{CaptureOptions, Error, OnLight, PointerShape, Result};
use farhand_proto::{Screen, ScreenId, ScreenShape};

use crate::banner::{Banner, OnBanner};
use crate::capture::Capture;
use crate::capture::pointer::PointerWatch;
use crate::clipboard::LinuxClipboard;
use crate::dark::Blackout;
use crate::input::LinuxInput;
use crate::outputs::Names;
use crate::own_screen::{self, OwnScreen};
use crate::place::Place;
use crate::screens;
use crate::sound::PipeWireSound;

/// The desktop this program runs in.
pub struct LinuxDesktop {
    place: Place,
    max_clipboard_bytes: usize,
    names: Arc<Names>,
    pointer: PointerWatch,
    clipboard: Mutex<Option<Arc<LinuxClipboard>>>,
    own_screen: Mutex<Option<OwnScreen>>,
}

impl LinuxDesktop {
    /// Finds the desktop. The error says what to do when there is none.
    /// Copies larger than `max_clipboard_bytes` stay on this PC.
    pub fn new(max_clipboard_bytes: usize) -> Result<Self> {
        Ok(Self::at(Place::from_env()?, max_clipboard_bytes))
    }

    pub(crate) fn at(place: Place, max_clipboard_bytes: usize) -> Self {
        Self {
            pointer: PointerWatch::new(place.clone()),
            place,
            max_clipboard_bytes,
            names: Arc::default(),
            clipboard: Mutex::new(None),
            own_screen: Mutex::new(None),
        }
    }

    /// Every screen that is on. The primary one is where the person works.
    pub fn screens(&self) -> Result<Vec<Screen>> {
        screens::list(&self.place, &self.names)
    }

    /// Whether this desktop can add a screen. Only Hyprland is asked for one.
    pub fn makes_screens(&self) -> bool {
        self.place.hyprland.is_some()
    }

    /// Adds a screen in this shape and brings the person's workspaces there,
    /// or gives the one that is there another shape. After an error there is
    /// none. `minder` is a program that calls [`crate::mind_screen`] with its
    /// input.
    pub fn shape_screen(&self, shape: &ScreenShape, minder: &mut Command) -> Result<ScreenId> {
        let Some(socket) = &self.place.hyprland else {
            return Err(Error::Unsupported(
                "This desktop isn't Hyprland, and farhand can't add a screen to it.".into(),
            ));
        };
        let mut known = lock(&self.own_screen);
        // It is dropped, and with it the screen goes, unless this works out.
        let own = match known.take() {
            Some(own) => {
                own.reshape(shape)?;
                own
            }
            None => OwnScreen::add(socket, shape, minder)?,
        };
        *known = Some(own);
        Ok(self.names.id(own_screen::NAME))
    }

    /// Puts the workspaces back and takes the screen away.
    pub fn remove_screen(&self) {
        *lock(&self.own_screen) = None;
    }

    /// Takes away a screen that an earlier farhand left behind. Only the one
    /// that runs may do this.
    pub fn tidy_screens(&self) -> Result<()> {
        let socket = self.place.hyprland.as_deref();
        socket.map_or(Ok(()), own_screen::tidy)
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

    /// Where the pointer is. Only Hyprland says so.
    pub fn pointer_at(&self) -> Option<(i32, i32)> {
        crate::hyprland::pointer_at(self.place.hyprland.as_ref()?)
    }

    /// What the pointer looks like, as of a moment ago. Asking keeps a thread
    /// looking at it. `None` where nobody says where it is.
    pub fn pointer_shape(&self) -> Option<PointerShape> {
        let socket = self.place.hyprland.clone()?;
        self.pointer
            .shape(|| Box::new(move || crate::hyprland::pointer_at(&socket)))
    }

    pub fn open_sound(&self) -> Result<PipeWireSound> {
        PipeWireSound::open(&self.place)
    }

    /// A strip above all windows. `Unsupported` where the desktop has no
    /// place for one.
    pub fn open_banner(&self, name: &str, on_event: OnBanner) -> Result<Banner> {
        Banner::open(&self.place, name, on_event)
    }

    /// Makes every screen black for whoever looks at it, and not in pictures
    /// of it. Only for a program that does nothing else and ends soon after
    /// `on_light` was called.
    pub fn black_out(&self, on_light: OnLight) -> Result<Blackout> {
        crate::power::can_lock()?;
        Blackout::start(&self.place, on_light)
    }

    /// Locks this PC, and returns once that can be seen or nothing is left
    /// to try. Whether it is known to be locked.
    pub fn lock(&self) -> bool {
        crate::power::lock_for_sure(&self.place)
    }

    /// The same one each time, unless the desktop closed it.
    pub fn clipboard(&self) -> Result<Arc<LinuxClipboard>> {
        let mut known = lock(&self.clipboard);
        if let Some(clipboard) = known.as_ref().filter(|clipboard| clipboard.is_open()) {
            return Ok(clipboard.clone());
        }
        let new = Arc::new(LinuxClipboard::open(&self.place, self.max_clipboard_bytes)?);
        *known = Some(new.clone());
        Ok(new)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
