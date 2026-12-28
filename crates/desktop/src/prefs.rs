//! What this app keeps beside the core's settings: how its own windows look
//! and behave.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use farhand_core::Settings;
use serde::{Deserialize, Serialize};

use crate::lang::tr;
use crate::viewer::{Quality, Wants};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Like the system, and English where farhand doesn't speak that.
    System,
    English,
    Arabic,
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
    pub language: Language,
    /// Closing the window hides it, and devices can still reach this PC.
    pub keep_running: bool,
    /// Windows only: with an administrator's rights, to control programs that
    /// have them.
    pub as_administrator: bool,
    /// Linux only: a laptop stays on with its lid closed while a device is
    /// connected or a file is on its way.
    pub lid_closed: bool,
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
    /// Picked in a viewer. Without it the core's limit counts, which also
    /// holds for what this PC sends and so isn't changed from there.
    pub viewer_fps: Option<u16>,
    pub viewer_kbps: Option<u32>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            language: Language::System,
            keep_running: true,
            as_administrator: false,
            lid_closed: true,
            notify: true,
            stop_key: String::from("Ctrl+Alt+Shift+Escape"),
            viewer_sound: true,
            viewer_stats: false,
            viewer_grab: true,
            viewer_pointer: true,
            viewer_size: Size::Full,
            viewer_fps: None,
            viewer_kbps: None,
        }
    }
}

impl Prefs {
    /// What a new viewer asks for.
    pub fn quality(&self, settings: &Settings) -> Quality {
        Quality {
            size: self.viewer_size,
            fps: self.viewer_fps.unwrap_or(settings.max_fps),
            kbps: self.viewer_kbps.unwrap_or(settings.max_kbps),
        }
    }

    /// Keeps what was picked in a viewer for the next one. What is the same
    /// as in the settings goes on following them.
    pub fn remember(&mut self, wants: &Wants, settings: &Settings) {
        let Quality { size, fps, kbps } = wants.quality;
        self.viewer_sound = wants.sound;
        self.viewer_stats = wants.stats;
        self.viewer_size = size;
        self.viewer_fps = (fps != settings.max_fps).then_some(fps);
        self.viewer_kbps = (kbps != settings.max_kbps).then_some(kbps);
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
        tr!(
            "{file} can't be read, so the usual settings are used: {why}",
            file = self.path.display(),
            why = why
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
