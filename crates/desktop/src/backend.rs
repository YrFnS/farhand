//! This PC as a device that can be controlled: its desktop, joined to the
//! encoders. The only file that knows the two system crates.

use std::sync::Arc;

use farhand_media::{Memory, OpusSource, PipelineSource};
use farhand_platform::{
    AudioSource, CaptureOptions, Clipboard, HostBackend, InputSink, Result, ScreenCapture,
    SoundCapture, VideoSource,
};
use farhand_proto::{PointerLook, Screen, VideoRequest, WakeTarget};

/// Plenty for stereo music, and nothing beside a picture.
const SOUND_KBPS: u32 = 128;

#[cfg(target_os = "linux")]
mod system {
    use farhand_linux::LinuxDesktop;

    use super::*;

    pub use farhand_linux::wake_targets;

    /// `wlr-screencopy` keeps that to itself.
    pub fn pointer_look() -> Option<PointerLook> {
        None
    }

    pub struct Desktop(LinuxDesktop);

    impl Desktop {
        /// The Wayland desktop checks the size of a copy as it reads one,
        /// and the core checks it against the setting.
        pub fn new(_max_clipboard_bytes: usize) -> Result<Self> {
            LinuxDesktop::new().map(Self)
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
    use farhand_windows::WindowsDesktop;

    use super::*;

    pub use farhand_windows::{pointer_look, wake_targets};

    pub struct Desktop(WindowsDesktop);

    impl Desktop {
        pub fn new(max_clipboard_bytes: usize) -> Result<Self> {
            farhand_windows::use_real_pixels();
            WindowsDesktop::new(max_clipboard_bytes).map(Self)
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
/// told to whoever tries to look at this one.
struct Pc(Result<Arc<system::Desktop>>);

impl Pc {
    fn desktop(&self) -> Result<&Arc<system::Desktop>> {
        self.0.as_ref().map_err(Clone::clone)
    }
}

impl HostBackend for Pc {
    fn screens(&self) -> Result<Vec<Screen>> {
        self.desktop()?.screens()
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        let desktop = Arc::clone(self.desktop()?);
        let options = CaptureOptions {
            screen: request.screen,
            max_fps: request.max_fps,
        };
        let open = move |memory| -> Result<Box<dyn ScreenCapture>> {
            Ok(Box::new(desktop.capture(&options, memory == Memory::Main)?))
        };
        Ok(Box::new(PipelineSource::new(request, Box::new(open))?))
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        Ok(Box::new(self.desktop()?.input()?))
    }

    fn opens_input_early(&self) -> bool {
        cfg!(target_os = "linux")
    }

    fn pointer_look(&self) -> Option<PointerLook> {
        system::pointer_look()
    }

    fn open_audio(&self) -> Result<Box<dyn AudioSource>> {
        let sound = self.desktop()?.sound()?;
        Ok(Box::new(OpusSource::new(Box::new(sound), SOUND_KBPS)?))
    }

    fn clipboard(&self) -> Option<Arc<dyn Clipboard>> {
        self.desktop().ok()?.clipboard().ok()
    }

    fn wake_targets(&self) -> Vec<WakeTarget> {
        system::wake_targets()
    }
}

pub fn host(max_clipboard_bytes: usize) -> Arc<dyn HostBackend> {
    Arc::new(Pc(system::Desktop::new(max_clipboard_bytes).map(Arc::new)))
}

/// The strip above all windows, where the desktop has a place for one.
#[cfg(target_os = "linux")]
pub fn banner(on_event: farhand_linux::OnBanner) -> Result<farhand_linux::Banner> {
    let name = crate::shell::Role::Strip.app_id();
    farhand_linux::LinuxDesktop::new()?.open_banner(name, on_event)
}
