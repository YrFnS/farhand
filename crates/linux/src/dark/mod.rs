//! Screens that show black while pictures of them stay as they are.
//!
//! The desktop hands each picture out before the graphics card gives it the
//! screen's own colours, so a black ramp there darkens the screen alone, the
//! pointer with it. Hyprland and Sway take the ramp back when this program
//! is gone, however it went. The light behind a flat screen stays on.

mod ramp;
mod rivals;

use std::io::{PipeWriter, pipe};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use farhand_platform::{Error, OnLight, Result};
use wayland_protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1;

use crate::outputs::{Output, Outputs};
use crate::own_screen;
use crate::place::Place;
use crate::wire::{Link, Woke, lacking};
use ramp::{Desk, Ramp};

/// A monitor that is unplugged first loses its ramp and then goes.
const GRACE: Duration = Duration::from_secs(1);
/// How screens are called that no monitor shows.
const UNSEEN: &str = "HEADLESS-";

/// The screens light up when this is dropped.
pub struct Blackout {
    /// Closing it ends the thread.
    wake: Option<PipeWriter>,
    thread: Option<JoinHandle<()>>,
}

impl Blackout {
    /// Every screen is black when this returns, and so is each that comes
    /// later. After an error they are all as they were.
    ///
    /// Only for a program that ends soon after `on_light` was called: the
    /// other screens stay dark for as long as it runs.
    pub(crate) fn start(place: &Place, on_light: OnLight) -> Result<Self> {
        if place.hyprland.is_some() {
            rivals::none_runs()?;
        }
        let failed = |e: std::io::Error| Error::Failed(format!("It can't start: {e}."));
        let (woken, wake) = pipe().map_err(failed)?;
        let (told, hears) = sync_channel(1);
        let place = place.clone();
        let thread = Builder::new()
            .name("dark".into())
            .spawn(move || run(&place, &woken.into(), &told, on_light))
            .map_err(failed)?;
        let blackout = Self {
            wake: Some(wake),
            thread: Some(thread),
        };
        let started = hears.recv();
        started.unwrap_or_else(|_| Err(Error::Failed("It ended at once.".into())))?;
        Ok(blackout)
    }
}

impl Drop for Blackout {
    fn drop(&mut self) {
        self.wake = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

fn run(place: &Place, woken: &OwnedFd, told: &SyncSender<Result<()>>, on_light: OnLight) {
    let mut screens = match Screens::darken(place) {
        Ok(screens) => screens,
        Err(why) => {
            _ = told.send(Err(why));
            return;
        }
    };
    _ = told.send(Ok(()));
    if let Err(why) = screens.keep(woken) {
        on_light(why);
        // Those that still are dark wait for whoever hears of it, who has to
        // lock this PC first.
        let mut byte = [0];
        _ = rustix::io::read(woken, &mut byte);
    }
}

struct Screens {
    link: Link<Desk>,
    manager: ZwlrGammaControlManagerV1,
    outputs: Outputs,
    dark: Vec<(Output, Ramp)>,
}

impl Screens {
    fn darken(place: &Place) -> Result<Self> {
        let link = Link::open(place, Desk)?;
        let manager = link
            .bind(1)
            .ok_or_else(|| lacking("make its screens dark"))?;
        let mut screens = Self {
            link,
            manager,
            outputs: Outputs::default(),
            dark: Vec::new(),
        };
        screens.follow()?;
        // Asked and answered, then the ramp and what becomes of it.
        screens.link.sync()?;
        screens.link.sync()?;
        match screens.dark.iter().find(|(_, ramp)| !ramp.holds()) {
            Some((output, _)) => Err(refused(output)),
            None => Ok(screens),
        }
    }

    /// Darkens the screens that are new, and forgets those that are gone.
    fn follow(&mut self) -> Result<()> {
        let outputs = self.outputs.refresh(&mut self.link)?;
        self.dark
            .retain(|(old, _)| outputs.iter().any(|output| output.proxy == old.proxy));
        for output in outputs {
            let known = self.dark.iter().any(|(old, _)| old.proxy == output.proxy);
            if !known && can_be_seen(&output.info().name) {
                let ramp = Ramp::black(&self.manager, &output.proxy, &self.link.handle());
                self.dark.push((output.clone(), ramp));
            }
        }
        Ok(())
    }

    /// Until it isn't wanted any more, which is no error.
    fn keep(&mut self, woken: &OwnedFd) -> Result<()> {
        let mut late = None;
        loop {
            self.follow()?;
            match self.dark.iter().find(|(_, ramp)| ramp.failed()) {
                None => late = None,
                Some((output, _)) => {
                    let until = *late.get_or_insert_with(|| Instant::now() + GRACE);
                    if Instant::now() >= until {
                        return Err(refused(output));
                    }
                }
            }
            if matches!(self.link.step(late, Some(woken.as_fd()))?, Woke::Other) {
                return Ok(());
            }
        }
    }
}

impl Drop for Screens {
    fn drop(&mut self) {
        self.dark.clear();
        // Nothing would send that any more once the connection is gone.
        _ = self.link.sync();
    }
}

/// The one that farhand adds for a phone, and the like, have no light.
fn can_be_seen(name: &str) -> bool {
    name != own_screen::NAME && !name.starts_with(UNSEEN)
}

fn refused(output: &Output) -> Error {
    Error::NotAllowed(format!(
        "The screen {} can't be made dark: that PC's desktop doesn't let farhand change its \
         colours. Close what else changes them there, such as a night light or a colour profile.",
        output.info().name
    ))
}

#[cfg(test)]
#[path = "../dark_tests.rs"]
mod tests;
