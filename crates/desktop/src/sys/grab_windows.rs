//! While a viewer has the keyboard, the Windows key, Alt+Tab and the like go
//! to it. Ctrl+Alt+Del never does: Windows gives that to no program.

use winit::window::Window;

use super::keyboard;

pub struct Grab;

impl Grab {
    pub fn new(_window: &Window) -> Self {
        Self
    }

    /// Whether the shortcuts go to the window now.
    pub fn set(&mut self, on: bool) -> bool {
        keyboard::hook(on);
        on
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        keyboard::hook(false);
    }
}
