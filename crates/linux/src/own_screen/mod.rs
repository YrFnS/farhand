//! A screen that exists only for whoever looks at this PC, in the shape of
//! their phone.
//!
//! A second program waits beside farhand for as long as the screen is there.
//! It hears when farhand is gone, however that happened, and then takes the
//! screen away and puts the person's windows back. Farhand itself leaves
//! that to it too, so there is one way back and not two.

mod floating;
mod homes;
mod keeper;
mod orders;

use std::io::{BufRead, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use farhand_proto::ScreenShape;
use serde_json::{Value, json};

use homes::Homes;
use keeper::Keeper;
use orders::{Hyprland, Order};

use crate::hyprland::is_there;

/// Hyprland calls the screen so, and people see it in their bar.
pub const NAME: &str = "farhand";
/// Hyprland sets up a screen in its own time.
const PATIENCE: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(15);
/// How long the way back is tried while Hyprland gives no answer.
const STUBBORN: Duration = Duration::from_secs(120);
const AGAIN: Duration = Duration::from_millis(250);
/// How long farhand waits for that. The minder goes on without it.
const POLITE: Duration = Duration::from_secs(5);

/// The screen goes when this is dropped.
pub struct OwnScreen {
    hyprland: Hyprland,
    /// `None` only at the very end.
    keeper: Option<Keeper>,
    minder: Child,
}

impl OwnScreen {
    /// `minder` is a program that calls [`mind`] and nothing else.
    pub fn add(socket: &Path, shape: &ScreenShape, minder: &mut Command) -> Result<Self> {
        tidy(socket)?;
        let hyprland = Hyprland::at(socket)?;
        let homes = Homes::now(&hyprland)?;
        let minder = start(minder, &hyprland, &homes)
            .map_err(|e| Error::Failed(format!("The screen's helper can't start: {e}.")))?;
        // From here on whatever goes wrong is put back.
        let mut own = Self {
            hyprland,
            keeper: None,
            minder,
        };
        let shape = fitting(shape);
        // First how it is to be, so that it never is anything else.
        own.hyprland.order(&Order::Shape(NAME, shape))?;
        own.hyprland.order(&Order::Create(NAME))?;
        wait(&own.hyprland, &shape)?;
        homes.leave(&own.hyprland)?;
        // The screen is worth having without this too.
        _ = floating::fit(&own.hyprland, None);
        own.keeper = Keeper::start(own.hyprland.clone(), shape).ok();
        Ok(own)
    }

    pub fn reshape(&self, shape: &ScreenShape) -> Result<()> {
        let shape = fitting(shape);
        if let Some(keeper) = &self.keeper {
            keeper.reshape(shape);
        }
        self.hyprland.order(&Order::Shape(NAME, shape))?;
        wait(&self.hyprland, &shape)?;
        _ = floating::fit(&self.hyprland, None);
        Ok(())
    }
}

/// Until it is there in this shape. One that is there in another is better
/// than none.
fn wait(hyprland: &Hyprland, shape: &ScreenShape) -> Result<()> {
    let end = Instant::now() + PATIENCE;
    loop {
        // It can be too busy with the new screen for an answer.
        let screens = hyprland.list("j/monitors").unwrap_or_default();
        let found = screens.iter().find(|screen| screen["name"] == NAME);
        let fits = found.is_some_and(|screen| {
            screen["width"] == shape.width && screen["height"] == shape.height
        });
        if fits {
            return Ok(());
        }
        if Instant::now() > end {
            return found.map(|_| ()).ok_or_else(|| {
                Error::Failed("Hyprland took the order for a screen and added none.".into())
            });
        }
        sleep(LOOK_AGAIN);
    }
}

impl Drop for OwnScreen {
    fn drop(&mut self) {
        // It would give the screen its shape again.
        self.keeper = None;
        // The end of its input is the sign to begin.
        drop(self.minder.stdin.take());
        let end = Instant::now() + POLITE;
        while matches!(self.minder.try_wait(), Ok(None)) && Instant::now() < end {
            sleep(LOOK_AGAIN);
        }
    }
}

/// The nearest shape that Hyprland takes as it is. It wants a whole number
/// of units on each side, and an encoder wants an even number of pixels.
fn fitting(shape: &ScreenShape) -> ScreenShape {
    // Quarters are fine enough for text, and make for short steps.
    let quarters = u32::from(shape.scale.saturating_add(12) / 25).max(1);
    let step = (1..=8).find(|units| units * quarters % 8 == 0);
    let step = step.unwrap_or(8) * quarters / 4;
    let side = |pixels: u32| (pixels / step).max(1) * step;
    ScreenShape {
        width: side(shape.width),
        height: side(shape.height),
        scale: u16::try_from(quarters * 25).unwrap_or(u16::MAX),
        fps: shape.fps,
    }
}

fn start(minder: &mut Command, hyprland: &Hyprland, homes: &Homes) -> std::io::Result<Child> {
    let mut child = minder
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Ctrl+C in a terminal goes to a whole group, and this one has to
        // stay for the end.
        .process_group(0)
        .spawn()?;
    let note = json!({
        "socket": hyprland.socket,
        "lua": hyprland.lua,
        "homes": homes.to_json(),
    });
    if let Some(stdin) = &mut child.stdin {
        writeln!(stdin, "{note}")?;
    }
    Ok(child)
}

/// Waits beside a farhand that has added a screen, and puts everything back
/// when its input ends.
pub fn mind(mut from: impl BufRead) {
    let mut note = String::new();
    let mut rest = Vec::new();
    // Nothing was added yet if the note never came whole.
    let read = from.read_line(&mut note);
    _ = from.read_to_end(&mut rest);
    let Ok(note) = serde_json::from_str::<Value>(&note) else {
        return;
    };
    if read.is_err() {
        return;
    }
    let hyprland = Hyprland {
        socket: PathBuf::from(note["socket"].as_str().unwrap_or_default()),
        lua: note["lua"] == true,
    };
    let homes = Homes::from_json(&note["homes"]);
    let end = Instant::now() + STUBBORN;
    while let Err(Error::Lost(_)) = homes.come_back(&hyprland) {
        // Where nobody listens any more there are no windows either. One
        // that only has no time, as while monitors change, has some later.
        if !is_there(&hyprland.socket) || Instant::now() > end {
            break;
        }
        sleep(AGAIN);
    }
}

/// Takes away what is left of a farhand whose minder was ended too.
pub fn tidy(socket: &Path) -> Result<()> {
    let hyprland = Hyprland::at(socket)?;
    if Homes::were_left(&hyprland)? {
        Homes::default().come_back(&hyprland)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../own_screen_tests.rs"]
mod tests;
