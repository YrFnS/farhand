use std::sync::Arc;

use farhand_platform::{CaptureOptions, Result};
use farhand_proto::Screen;

use crate::screens::ScreenList;
use crate::{WindowsCapture, WindowsClipboard, WindowsInput, WindowsSound};

/// This PC, as something to look at and to control. The desktop app keeps one
/// and adds the encoders.
///
/// Call [`use_real_pixels`](crate::use_real_pixels) before making it.
pub struct WindowsDesktop {
    screens: Arc<ScreenList>,
    clipboard: Arc<WindowsClipboard>,
}

impl WindowsDesktop {
    /// Copies larger than `max_clipboard_bytes` stay on this PC.
    pub fn new(max_clipboard_bytes: usize) -> Result<Self> {
        Ok(Self {
            screens: Arc::default(),
            clipboard: Arc::new(WindowsClipboard::open(max_clipboard_bytes)?),
        })
    }

    /// The main screen first. A screen keeps its id until the app ends.
    pub fn screens(&self) -> Vec<Screen> {
        self.screens.screens()
    }

    /// Call it on the thread that will read the pictures.
    pub fn open_capture(
        &self,
        options: &CaptureOptions,
        memory_only: bool,
    ) -> Result<WindowsCapture> {
        WindowsCapture::open(Arc::clone(&self.screens), options, memory_only)
    }

    pub fn open_input(&self) -> WindowsInput {
        WindowsInput::open(Arc::clone(&self.screens))
    }

    /// Call it on the thread that will read the sound.
    pub fn open_sound(&self) -> Result<WindowsSound> {
        WindowsSound::open()
    }

    pub fn clipboard(&self) -> Arc<WindowsClipboard> {
        Arc::clone(&self.clipboard)
    }
}
