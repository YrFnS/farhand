//! This PC as a device that can be controlled: its desktop, joined to the
//! encoders. The only file that knows the two system crates.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use farhand_media::{Memory, OpusSource, PipelineSource};
use farhand_platform::{
    AudioSource, CaptureOptions, Clipboard, Darkness, Error, HostBackend, InputSink, OnLight,
    Place, PointerShape, Result, ScreenCapture, SoundCapture, VideoSource,
};
use farhand_proto::{PowerAct, Screen, VideoRequest, WakeTarget};
#[cfg(target_os = "linux")]
use farhand_proto::{ScreenId, ScreenShape};

pub use system::{black_out, lock};

use crate::sys::dark::Holder;

/// Plenty for stereo music, and nothing beside a picture.
const SOUND_KBPS: u32 = 128;

#[cfg(target_os = "linux")]
mod system {
    use std::os::unix::process::CommandExt;

    use farhand_linux::LinuxDesktop;

    use super::*;

    pub use farhand_linux::{power, wake_targets};

    pub fn black_out(on_light: OnLight) -> Result<farhand_linux::Blackout> {
        LinuxDesktop::new(0)?.black_out(on_light)
    }

    /// Whether it is known to be locked.
    pub fn lock() -> bool {
        // Without a desktop there is nothing to lock.
        LinuxDesktop::new(0).is_ok_and(|desktop| desktop.lock())
    }

    /// It is this very program, also when its file was replaced by a newer one
    /// meanwhile.
    #[allow(clippy::unnecessary_wraps, reason = "Windows may not find it")]
    pub fn helper(role: &str) -> Result<std::process::Command> {
        let mut helper = std::process::Command::new("/proc/self/exe");
        // Ctrl+C in a terminal goes to a whole group, and this one has to stay
        // for the end.
        helper.arg(role).process_group(0);
        Ok(helper)
    }

    pub struct Desktop(LinuxDesktop);

    impl Desktop {
        pub fn new(max_clipboard_bytes: usize) -> Result<Self> {
            let desktop = LinuxDesktop::new(max_clipboard_bytes)?;
            // Without an answer from Hyprland there is nothing to clear up.
            _ = desktop.tidy_screens();
            Ok(Self(desktop))
        }

        pub fn screens(&self) -> Result<Vec<Screen>> {
            self.0.screens()
        }

        pub fn capture(
            &self,
            options: &CaptureOptions,
            main: bool,
        ) -> Result<impl ScreenCapture + use<>> {
            self.0.open_capture(options, main)
        }

        pub fn input(&self) -> Result<impl InputSink + use<>> {
            self.0.open_input()
        }

        pub fn pointer_at(&self) -> Option<(i32, i32)> {
            self.0.pointer_at()
        }

        pub fn pointer_shape(&self) -> Option<PointerShape> {
            self.0.pointer_shape()
        }

        pub fn makes_screens(&self) -> bool {
            self.0.makes_screens()
        }

        pub fn shape_screen(&self, shape: &ScreenShape) -> Result<ScreenId> {
            let mut minder = helper(crate::cli::MIND_SCREEN)?;
            self.0.shape_screen(shape, &mut minder)
        }

        pub fn remove_screen(&self) {
            self.0.remove_screen();
        }

        pub fn sound(&self) -> Result<impl SoundCapture + use<>> {
            self.0.open_sound()
        }

        pub fn clipboard(&self) -> Result<Arc<dyn Clipboard>> {
            Ok(self.0.clipboard()?)
        }
    }
}

#[cfg(windows)]
mod system {
    use std::os::windows::process::CommandExt;

    use farhand_windows::WindowsDesktop;
    use windows::Win32::System::Threading::DETACHED_PROCESS;

    use super::*;

    pub use farhand_windows::{lock, power, wake_targets};

    pub fn black_out(on_light: OnLight) -> Result<farhand_windows::Cover> {
        farhand_windows::use_real_pixels();
        farhand_windows::Cover::open(on_light)
    }

    /// It is this very program.
    pub fn helper(role: &str) -> Result<std::process::Command> {
        let program = std::env::current_exe()
            .map_err(|e| Error::Failed(format!("farhand doesn't find itself: {e}.")))?;
        let mut helper = std::process::Command::new(program);
        // Whoever closes a terminal ends all programs in it, and this one has
        // to stay for the end.
        helper.arg(role).creation_flags(DETACHED_PROCESS.0);
        Ok(helper)
    }

    pub struct Desktop(WindowsDesktop);

    impl Desktop {
        pub fn new(max_clipboard_bytes: usize) -> Result<Self> {
            farhand_windows::use_real_pixels();
            WindowsDesktop::new(max_clipboard_bytes).map(Self)
        }

        #[allow(clippy::unused_self, reason = "Linux has to ask its desktop")]
        pub fn pointer_at(&self) -> Option<(i32, i32)> {
            farhand_windows::pointer_at()
        }

        #[allow(clippy::unused_self, reason = "Linux has to ask its desktop")]
        pub fn pointer_shape(&self) -> Option<PointerShape> {
            farhand_windows::pointer_look().map(PointerShape::Look)
        }

        pub fn screens(&self) -> Result<Vec<Screen>> {
            Ok(self.0.screens())
        }

        pub fn capture(
            &self,
            options: &CaptureOptions,
            main: bool,
        ) -> Result<impl ScreenCapture + use<>> {
            self.0.open_capture(options, main)
        }

        pub fn input(&self) -> Result<impl InputSink + use<>> {
            Ok(self.0.open_input())
        }

        pub fn sound(&self) -> Result<impl SoundCapture + use<>> {
            self.0.open_sound()
        }

        pub fn clipboard(&self) -> Result<Arc<dyn Clipboard>> {
            Ok(self.0.clipboard())
        }
    }
}

/// Without a desktop farhand still runs, to look at others. The reason is
/// told to whoever tries to look at this one, and in the main window. It is
/// looked for again whenever it is needed, as it may only be late.
pub struct Pc {
    max_clipboard_bytes: usize,
    desktop: Mutex<Option<Arc<system::Desktop>>>,
}

impl Pc {
    pub fn new(max_clipboard_bytes: usize) -> Self {
        Self {
            max_clipboard_bytes,
            desktop: Mutex::new(None),
        }
    }

    fn desktop(&self) -> Result<Arc<system::Desktop>> {
        let mut known = self.desktop.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(desktop) = known.as_ref() {
            return Ok(Arc::clone(desktop));
        }
        let new = Arc::new(system::Desktop::new(self.max_clipboard_bytes)?);
        *known = Some(Arc::clone(&new));
        Ok(new)
    }

    /// Why this PC can't be controlled.
    pub fn trouble(&self) -> Option<Error> {
        self.desktop().err()
    }
}

impl HostBackend for Pc {
    fn screens(&self) -> Result<Vec<Screen>> {
        self.desktop()?.screens()
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        let desktop = self.desktop()?;
        let options = CaptureOptions {
            screen: request.screen,
            max_fps: request.max_fps,
        };
        let open = move |memory| -> Result<Box<dyn ScreenCapture>> {
            Ok(Box::new(desktop.capture(&options, memory == Memory::Main)?))
        };
        Ok(Box::new(PipelineSource::new(request, Box::new(open))?))
    }

    /// Windows gives a program one copy of each screen.
    fn shows_a_screen_once(&self) -> bool {
        cfg!(windows)
    }

    #[cfg(target_os = "linux")]
    fn makes_screens(&self) -> bool {
        self.desktop().is_ok_and(|desktop| desktop.makes_screens())
    }

    #[cfg(target_os = "linux")]
    fn shape_screen(&self, shape: &ScreenShape) -> Result<ScreenId> {
        self.desktop()?.shape_screen(shape)
    }

    #[cfg(target_os = "linux")]
    fn remove_screen(&self) {
        if let Ok(desktop) = self.desktop() {
            desktop.remove_screen();
        }
    }

    fn darkens(&self) -> bool {
        true
    }

    fn darken(&self, on_light: OnLight) -> Result<Box<dyn Darkness>> {
        let mut program = system::helper(crate::cli::HOLD_DARK)?;
        Ok(Box::new(Holder::start(&mut program, on_light)?))
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        Ok(Box::new(self.desktop()?.input()?))
    }

    fn opens_input_early(&self) -> bool {
        cfg!(target_os = "linux")
    }

    fn pointer_shape(&self) -> Option<PointerShape> {
        self.desktop().ok()?.pointer_shape()
    }

    fn pointer_at(&self) -> Option<(i32, i32)> {
        self.desktop().ok()?.pointer_at()
    }

    fn open_audio(&self) -> Result<Box<dyn AudioSource>> {
        let sound = self.desktop()?.sound()?;
        Ok(Box::new(OpusSource::new(Box::new(sound), SOUND_KBPS)?))
    }

    fn clipboard(&self) -> Option<Arc<dyn Clipboard>> {
        self.desktop().ok()?.clipboard().ok()
    }

    fn power(&self, act: PowerAct) -> Result<()> {
        system::power(act)
    }

    fn places(&self) -> Result<Vec<Place>> {
        let home = dirs::home_dir().map(|path| Place {
            name: "Home".into(),
            path,
        });
        let mut places: Vec<Place> = home.into_iter().collect();
        #[cfg(windows)]
        places.extend(('A'..='Z').filter_map(|letter| {
            let path = PathBuf::from(format!("{letter}:\\"));
            let name = format!("Disk {letter}:");
            path.is_dir().then_some(Place { name, path })
        }));
        #[cfg(not(windows))]
        places.push(Place {
            name: "Whole computer".into(),
            path: PathBuf::from("/"),
        });
        Ok(places)
    }

    fn wake_targets(&self) -> Vec<WakeTarget> {
        system::wake_targets()
    }
}

/// The strip above all windows, where the desktop has a place for one.
#[cfg(target_os = "linux")]
pub fn banner(on_event: farhand_linux::OnBanner) -> Result<farhand_linux::Banner> {
    let name = crate::shell::Role::Strip.app_id();
    farhand_linux::LinuxDesktop::new(0)?.open_banner(name, on_event)
}
