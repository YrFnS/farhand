use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{LARGEST_COPY, eventually};
use crate::desktop::LinuxDesktop;
use crate::place::Place;

/// Sway without a screen or a graphics card, seen by nobody else.
pub struct Sway {
    process: Child,
    pub folder: PathBuf,
    pub place: Place,
}

impl Sway {
    /// `config` goes after the few lines every test needs.
    pub fn start(config: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("fh-{}-{count}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&folder).unwrap();
        let file = folder.join("config");
        let lines = "xwayland disable\ndefault_border none\nfocus_follows_mouse no\n";
        fs::write(&file, format!("{lines}{config}\n")).unwrap();
        let log = File::create(folder.join("log")).unwrap();
        let process = Command::new("sway")
            .arg("-c")
            .arg(&file)
            .env("XDG_RUNTIME_DIR", &folder)
            .env("SWAYSOCK", folder.join("ipc"))
            .env("WLR_BACKENDS", "headless")
            .env("WLR_RENDERER", "pixman")
            .env("WLR_LIBINPUT_NO_DEVICES", "1")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let mut sway = Self {
            process,
            place: Place {
                wayland: folder.join("wayland-1"),
                hyprland: None,
                pipewire: None,
            },
            folder,
        };
        eventually("sway starts", || {
            let ended = sway.process.try_wait().unwrap();
            assert!(ended.is_none(), "sway ended: {}", sway.log());
            sway.try_tell("nop").then_some(())
        });
        sway
    }

    fn log(&self) -> String {
        fs::read_to_string(self.folder.join("log")).unwrap_or_default()
    }

    fn try_tell(&self, command: &str) -> bool {
        self.program("swaymsg")
            .args(["-q", "--", command])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    /// Runs one of Sway's own commands.
    pub fn tell(&self, command: &str) {
        assert!(self.try_tell(command), "sway didn't take: {command}");
    }

    /// A program that will find this Sway.
    pub fn program(&self, name: &str) -> Command {
        let mut command = Command::new(name);
        command
            .env("XDG_RUNTIME_DIR", &self.folder)
            .env("SWAYSOCK", self.folder.join("ipc"))
            .env("WAYLAND_DISPLAY", &self.place.wayland);
        command
    }

    pub fn desktop(&self) -> LinuxDesktop {
        LinuxDesktop::at(self.place.clone(), LARGEST_COPY)
    }
}

impl Drop for Sway {
    fn drop(&mut self) {
        _ = self.process.kill();
        _ = self.process.wait();
        _ = fs::remove_dir_all(&self.folder);
    }
}
