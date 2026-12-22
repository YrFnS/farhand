use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use farhand_platform::{Error, Result};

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
    /// The desktop this program was started in.
    pub fn from_env() -> Result<Self> {
        Self::from_vars(|name| env::var_os(name).filter(|value| !value.is_empty()))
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

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
