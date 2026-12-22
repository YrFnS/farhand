//! The strip that says who controls this PC.
//!
//! On Hyprland and desktops like it, it is drawn over everything, full-screen
//! programs too. Elsewhere it is a window that asks to stay on top.

use i_slint_backend_winit::WinitWindowAccessor;
use slint::{CloseRequestResponse, ComponentHandle, PlatformError};
use winit::dpi::PhysicalPosition;

use super::App;
use crate::Strip;
use crate::shell::{Role, with_role};

pub struct Shown {
    ui: Strip,
    #[cfg(target_os = "linux")]
    above: Option<super::above::Above>,
}

impl Shown {
    pub fn open(text: &str) -> Result<Self, PlatformError> {
        #[cfg(target_os = "linux")]
        match super::above::Above::open() {
            Ok((above, ui)) => {
                ui.on_stop(App::stop_hosting);
                ui.set_text(text.into());
                let above = Some(above);
                return Ok(Self { ui, above });
            }
            Err(why) => eprintln!("farhand: the strip is an ordinary window: {why}"),
        }
        Self::window(text)
    }

    fn window(text: &str) -> Result<Self, PlatformError> {
        let ui = with_role(Role::Strip, Strip::new)?;
        ui.on_stop(App::stop_hosting);
        ui.set_text(text.into());
        // It goes when the session does, not before.
        ui.window()
            .on_close_requested(|| CloseRequestResponse::KeepWindowShown);
        ui.show()?;
        let shown = Self {
            ui,
            #[cfg(target_os = "linux")]
            above: None,
        };
        shown.place_soon();
        Ok(shown)
    }

    pub fn say(&self, text: &str) {
        if self.ui.get_text() == text {
            return;
        }
        self.ui.set_text(text.into());
        self.place_soon();
    }

    /// Once the window is there, or has its new width.
    fn place_soon(&self) {
        #[cfg(target_os = "linux")]
        if self.above.is_some() {
            return;
        }
        let weak = self.ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
            if let Some(ui) = weak.upgrade() {
                ui.window().with_winit_window(top_middle);
            }
        });
    }

    /// Draws what changed, if this is ours to draw.
    pub fn draw(&self) {
        #[cfg(target_os = "linux")]
        if let Some(above) = &self.above {
            above.draw(&self.ui);
        }
    }

    #[cfg(target_os = "linux")]
    pub fn event(&mut self, event: farhand_linux::BannerEvent) {
        if let Some(above) = &mut self.above {
            above.event(event);
        }
    }

    pub fn close(self) -> Result<(), PlatformError> {
        self.ui.hide()
    }
}

/// Wayland doesn't let a window say where it goes, and gives no monitor here.
fn top_middle(window: &winit::window::Window) {
    let Some(monitor) = window
        .primary_monitor()
        .or_else(|| window.current_monitor())
    else {
        return;
    };
    let (corner, size) = (monitor.position(), monitor.size());
    let x = corner.x + (size.width as i32 - window.outer_size().width as i32) / 2;
    window.set_outer_position(PhysicalPosition::new(x, corner.y + 6));
}
