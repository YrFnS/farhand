//! While someone looks at this PC its screen is on. It neither goes dark nor
//! locks by itself.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use farhand_platform::Result;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1;
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_v1::{
    Event, Mode, ZwlrOutputPowerV1,
};

use super::Desk;
use crate::outputs::Output;
use crate::wire::{Link, ignore_events};

/// How long a screen may take to come on.
const WAKING: Duration = Duration::from_secs(3);

ignore_events!(Desk: WlCompositor, WlSurface, ZwpIdleInhibitManagerV1, ZwpIdleInhibitorV1,
    ZwlrOutputPowerManagerV1);

/// Lasts as long as the connection. A desktop that can't do it shows its
/// screen all the same.
pub fn keep_awake(link: &mut Link<Desk>, output: &Output) -> Result<()> {
    let handle = link.handle();
    let idle = (
        link.bind::<ZwpIdleInhibitManagerV1>(1),
        link.bind::<WlCompositor>(4),
    );
    if let (Some(manager), Some(compositor)) = idle {
        // It wants a surface. One that is never shown counts as in use.
        let surface = compositor.create_surface(&handle, ());
        manager.create_inhibitor(&surface, &handle, ());
    }
    let Some(manager) = link.bind::<ZwlrOutputPowerManagerV1>(1) else {
        return link.sync();
    };
    let lit = Arc::new(Lit::default());
    let power = manager.get_output_power(&output.proxy, &handle, lit.clone());
    link.sync()?;
    if lit.is(Mode::Off) {
        power.set_mode(Mode::On);
        link.wait(Instant::now() + WAKING, |_| !lit.is(Mode::Off))?;
    }
    power.destroy();
    manager.destroy();
    link.flush()
}

/// What the desktop last said: 0 is nothing yet, else one more than the mode.
#[derive(Default)]
struct Lit(AtomicU8);

impl Lit {
    fn number(mode: Mode) -> u8 {
        if mode == Mode::Off { 1 } else { 2 }
    }

    fn is(&self, mode: Mode) -> bool {
        self.0.load(Ordering::Acquire) == Self::number(mode)
    }
}

impl Dispatch<ZwlrOutputPowerV1, Arc<Lit>> for Desk {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputPowerV1,
        event: Event,
        lit: &Arc<Lit>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Event::Mode {
            mode: WEnum::Value(mode),
        } = event
        {
            lit.0.store(Lit::number(mode), Ordering::Release);
        }
    }
}

#[cfg(test)]
#[path = "awake_tests.rs"]
mod tests;
