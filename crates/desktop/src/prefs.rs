//! What this app keeps beside the core's settings: how its own windows look
//! and behave.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// The largest picture a viewer asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Full,
    Up1440,
    Up1080,
    Up720,
}

impl Size {
    pub const ALL: [Self; 4] = [Self::Full, Self::Up1440, Self::Up1080, Self::Up720];

    /// For a picture of this shape. A phone's is taller than wide, and its
    /// long side counts.
    pub fn fit(self, width: u32, height: u32) -> Option<(u32, u32)> {
        let (long, short) = match self {
            Self::Full => return None,
            Self::Up1440 => (2560, 1440),
            Self::Up1080 => (1920, 1080),
            Self::Up720 => (1280, 720),
        };
        Some(if width >= height {
            (long, short)
        } else {
            (short, long)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    /// Closing the window hides it, and devices can still reach this PC.
    pub keep_running: bool,
    /// The system tells of errors and files while nobody looks at the window.
    pub notify: bool,
    /// Windows only. On Hyprland the key is bound in its own settings.
    pub stop_key: String,
    pub viewer_sound: bool,
    pub viewer_stats: bool,
    pub viewer_grab: bool,
    /// This PC draws the pointer over another PC's picture.
    pub viewer_pointer: bool,
    pub viewer_size: Size,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            keep_running: true,
            notify: true,
            stop_key: String::from("Ctrl+Alt+Shift+Escape"),
            viewer_sound: true,
            viewer_stats: false,
            viewer_grab: true,
            viewer_pointer: true,
            viewer_size: Size::Full,
        }
    }
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("desktop.json"),
        }
    }

    /// The defaults when there is no file. A file that makes no sense is
    /// left alone and said, so nothing a person wrote is lost.
    pub fn load(&self) -> (Prefs, Option<String>) {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Prefs::default(), None);
            }
            Err(error) => return (Prefs::default(), Some(self.trouble(&error.to_string()))),
        };
        match serde_json::from_slice(&bytes) {
            Ok(prefs) => (prefs, None),
            Err(error) => (Prefs::default(), Some(self.trouble(&error.to_string()))),
        }
    }

    fn trouble(&self, why: &str) -> String {
        format!(
            "{} can't be read, so the usual settings are used: {why}",
            self.path.display()
        )
    }

    /// Whole or not at all: a crash in between leaves the old file.
    pub fn save(&self, prefs: &Prefs) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.path.with_extension("json.new");
        let mut file = fs::File::create(&new)?;
        file.write_all(&serde_json::to_vec_pretty(prefs)?)?;
        file.sync_all()?;
        fs::rename(new, &self.path)
    }
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
