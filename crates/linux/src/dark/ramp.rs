//! What the graphics card makes of each level of a colour on its way to one
//! screen: here always black.

use std::fs::File;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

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

type State = Arc<AtomicU8>;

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
        self.state.load(Ordering::Relaxed) == SET
    }

    pub fn failed(&self) -> bool {
        self.state.load(Ordering::Relaxed) == FAILED
    }
}

impl Drop for Ramp {
    fn drop(&mut self) {
        self.control.destroy();
    }
}

/// All zeros, for red, green and blue.
fn zeros(size: u32) -> std::io::Result<File> {
    let file = File::from(memfd_create("farhand-dark", MemfdFlags::CLOEXEC)?);
    file.set_len(u64::from(size) * 3 * 2)?;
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
            control::Event::GammaSize { size } => match zeros(size) {
                Ok(ramp) => {
                    control.set_gamma(ramp.as_fd());
                    SET
                }
                Err(_) => FAILED,
            },
            // It never works again after this.
            control::Event::Failed => FAILED,
            _ => return,
        };
        state.store(now, Ordering::Relaxed);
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
