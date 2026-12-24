//! While a viewer has the keyboard, the Windows key, Alt+Tab and the like go
//! to it. Ctrl+Alt+Del never does: Windows gives that to no program.

use winit::window::Window;

use super::keyboard;

pub struct Grab {
    id: u32,
}

impl Grab {
    pub fn new(_window: &Window) -> Self {
        Self {
            id: keyboard::new_owner(),
        }
    }

    /// Whether the shortcuts go to the window now.
    pub fn set(&mut self, on: bool) -> bool {
        keyboard::hook(self.id, on);
        on
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        keyboard::hook(self.id, false);
    }
}
