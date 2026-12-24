use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use farhand_platform::{Error, Result};

use crate::hyprland::is_there;

/// Where one desktop's sockets are. Everything opens connections of its own,
/// so that a slow picture never holds up a key.
#[derive(Debug, Clone)]
pub struct Place {
    pub wayland: PathBuf,
    /// Hyprland's own socket for questions, when this is Hyprland.
    pub hyprland: Option<PathBuf>,
    /// `None` lets PipeWire look in the usual place.
    pub pipewire: Option<PathBuf>,
}

impl Place {
    /// The desktop this program was started in. One that a service started
    /// knows of none, and takes the only Hyprland that runs for this person.
    pub fn from_env() -> Result<Self> {
        let var = |name: &str| env::var_os(name).filter(|value| !value.is_empty());
        Self::from_vars(var).or_else(|nowhere| {
            let runtime = var("XDG_RUNTIME_DIR").map(PathBuf::from);
            runtime.and_then(|runtime| only(&runtime)).ok_or(nowhere)
        })
    }

    fn from_vars(var: impl Fn(&str) -> Option<OsString>) -> Result<Self> {
        let nowhere = || {
            Error::Unsupported(
                "There is no Hyprland desktop here. Start farhand from inside Hyprland, not from \
                 a text console or over SSH."
                    .into(),
            )
        };
        let runtime = var("XDG_RUNTIME_DIR").map(PathBuf::from);
        let display = PathBuf::from(var("WAYLAND_DISPLAY").ok_or_else(nowhere)?);
        let wayland = if display.is_absolute() {
            display
        } else {
            runtime.as_ref().ok_or_else(nowhere)?.join(display)
        };
        let hyprland = var("HYPRLAND_INSTANCE_SIGNATURE")
            .zip(runtime)
            .map(|(instance, runtime)| runtime.join("hypr").join(instance).join(".socket.sock"));
        Ok(Self {
            wayland,
            hyprland,
            pipewire: None,
        })
    }
}

/// The Hyprland that runs in this folder, unless there are several. Each
/// leaves a note there with its number and the name of its display.
fn only(runtime: &Path) -> Option<Place> {
    let mut places = runtime.join("hypr").read_dir().ok()?.filter_map(|entry| {
        let folder = entry.ok()?.path();
        let note = std::fs::read_to_string(folder.join("hyprland.lock")).ok()?;
        let display = note.lines().nth(1).filter(|name| !name.is_empty())?;
        let hyprland = folder.join(".socket.sock");
        // One that crashed leaves its folder behind.
        is_there(&hyprland).then(|| Place {
            wayland: runtime.join(display),
            hyprland: Some(hyprland),
            pipewire: None,
        })
    });
    places.next().filter(|_| places.next().is_none())
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
