//! What the graphics card makes of each level of a colour on its way to one
//! screen: here always black, and at the end what it was.

use std::fs::File;
use std::io::{Seek, Write};
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_manager_v1::{
    self as manager, ZwlrGammaControlManagerV1,
};
use wayland_protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_v1::{
    self as control, ZwlrGammaControlV1,
};

pub struct Desk;

const SET: u8 = 1;
const FAILED: u8 = 2;

type State = Arc<Told>;

/// What the desktop said.
#[derive(Default)]
pub struct Told {
    now: AtomicU8,
    /// How many levels a colour has.
    levels: AtomicU32,
}

/// The screen gets its colours back when this is dropped.
pub struct Ramp {
    control: ZwlrGammaControlV1,
    state: State,
}

impl Ramp {
    /// The desktop first says how long the ramp has to be, and gets it then.
    pub fn black(
        manager: &ZwlrGammaControlManagerV1,
        output: &WlOutput,
        handle: &QueueHandle<Desk>,
    ) -> Self {
        let state = State::default();
        Self {
            control: manager.get_gamma_control(output, handle, state.clone()),
            state,
        }
    }

    pub fn holds(&self) -> bool {
        self.state.now.load(Ordering::Relaxed) == SET
    }

    pub fn failed(&self) -> bool {
        self.state.now.load(Ordering::Relaxed) == FAILED
    }
}

impl Drop for Ramp {
    fn drop(&mut self) {
        // Hyprland draws a screen anew for a ramp and not for the end of one,
        // so one on which nothing moves would stay black.
        let levels = self.state.levels.load(Ordering::Relaxed);
        if self.holds()
            && let Ok(plain) = ramp(levels, |level| level * 0xFFFF / (levels - 1).max(1))
        {
            self.control.set_gamma(plain.as_fd());
        }
        self.control.destroy();
    }
}

/// The same for red, green and blue.
fn ramp(levels: u32, becomes: impl Fn(u32) -> u32) -> std::io::Result<File> {
    let one = (0..levels).flat_map(|level| (becomes(level) as u16).to_ne_bytes());
    let mut file = File::from(memfd_create("farhand-dark", MemfdFlags::CLOEXEC)?);
    file.write_all(&one.collect::<Vec<u8>>().repeat(3))?;
    // The desktop reads on from here.
    file.rewind()?;
    Ok(file)
}

impl Dispatch<ZwlrGammaControlV1, State> for Desk {
    fn event(
        _: &mut Self,
        control: &ZwlrGammaControlV1,
        event: control::Event,
        state: &State,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let now = match event {
            control::Event::GammaSize { size } => match ramp(size, |_| 0) {
                Ok(black) => {
                    control.set_gamma(black.as_fd());
                    state.levels.store(size, Ordering::Relaxed);
                    SET
                }
                Err(_) => FAILED,
            },
            // It never works again after this.
            control::Event::Failed => FAILED,
            _ => return,
        };
        state.now.store(now, Ordering::Relaxed);
    }
}

impl Dispatch<ZwlrGammaControlManagerV1, ()> for Desk {
    fn event(
        _: &mut Self,
        _: &ZwlrGammaControlManagerV1,
        _: manager::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
