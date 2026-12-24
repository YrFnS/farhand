//! While someone looks at this PC its screen is on. It neither goes dark nor
//! locks by itself.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use farhand_platform::Result;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self as layer_surface, ZwlrLayerSurfaceV1,
};
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1;
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_v1::{
    Event, Mode, ZwlrOutputPowerV1,
};

use super::Desk;
use crate::outputs::Output;
use crate::wire::{ANSWER, Link, ignore_events};

/// How long a screen may take to come on.
const WAKING: Duration = Duration::from_secs(3);

ignore_events!(Desk: WlCompositor, WlRegion, WlSurface, ZwlrLayerShellV1,
    WpSinglePixelBufferManagerV1, ZwpIdleInhibitManagerV1, ZwpIdleInhibitorV1,
    ZwlrOutputPowerManagerV1);

/// Lasts as long as the connection. A desktop that can't do it shows its
/// screen all the same.
pub fn keep_awake(link: &mut Link<Desk>, output: &Output) -> Result<()> {
    wake(link, output)?;
    let handle = link.handle();
    let idle = (
        link.bind::<ZwpIdleInhibitManagerV1>(1),
        link.bind::<WlCompositor>(4),
    );
    if let (Some(manager), Some(compositor)) = idle {
        let surface = compositor.create_surface(&handle, ());
        show(link, output, &compositor, &surface)?;
        // After that, because Sway looks at the surface just once, here.
        manager.create_inhibitor(&surface, &handle, ());
    }
    link.sync()
}

/// Newer Sways only count a surface that is shown. This one is a single clear
/// pixel behind all windows, which no mouse can touch.
fn show(
    link: &mut Link<Desk>,
    output: &Output,
    compositor: &WlCompositor,
    surface: &WlSurface,
) -> Result<()> {
    let handle = link.handle();
    let (Some(shell), Some(pixels)) = (
        link.bind::<ZwlrLayerShellV1>(1),
        link.bind::<WpSinglePixelBufferManagerV1>(1),
    ) else {
        return Ok(());
    };
    let placed = Arc::new(AtomicBool::new(false));
    let role = shell.get_layer_surface(
        surface,
        Some(&output.proxy),
        Layer::Background,
        "farhand-awake".into(),
        &handle,
        placed.clone(),
    );
    role.set_size(1, 1);
    // Bars and the like don't move it, nor it them.
    role.set_exclusive_zone(-1);
    let nowhere = compositor.create_region(&handle, ());
    surface.set_input_region(Some(&nowhere));
    nowhere.destroy();
    surface.commit();
    if link.wait(Instant::now() + ANSWER, |_| placed.load(Ordering::Acquire))? {
        let clear = pixels.create_u32_rgba_buffer(0, 0, 0, 0, &handle, ());
        surface.attach(Some(&clear), 0, 0);
        surface.commit();
    }
    Ok(())
}

impl Dispatch<ZwlrLayerSurfaceV1, Arc<AtomicBool>> for Desk {
    fn event(
        _: &mut Self,
        role: &ZwlrLayerSurfaceV1,
        event: layer_surface::Event,
        placed: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let layer_surface::Event::Configure { serial, .. } = event {
            role.ack_configure(serial);
            placed.store(true, Ordering::Release);
        }
    }
}

fn wake(link: &mut Link<Desk>, output: &Output) -> Result<()> {
    let handle = link.handle();
    let Some(manager) = link.bind::<ZwlrOutputPowerManagerV1>(1) else {
        return Ok(());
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
