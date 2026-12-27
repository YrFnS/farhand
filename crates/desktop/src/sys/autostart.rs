//! Start at login, for this person only.
//!
//! On Linux that is a systemd user unit for `graphical-session.target`.
//! Hyprland reads no XDG autostart entries itself: where they work, systemd
//! starts them for that same target. The unit also brings farhand back after
//! a crash, which matters for a PC that is reached from elsewhere. A Hyprland
//! that was started without uwsm never reaches the target; the note says
//! which line does the same there.

use std::path::Path;

pub use here::{is_on, set};

/// One argument of a unit's `ExecStart`.
#[cfg_attr(windows, expect(dead_code, reason = "Linux only"))]
fn quoted(program: &Path) -> String {
    let mut text = String::from("\"");
    for letter in program.to_string_lossy().chars() {
        match letter {
            '"' | '\\' => text.extend(['\\', letter]),
            '%' => text.push_str("%%"),
            '$' => text.push_str("$$"),
            other => text.push(other),
        }
    }
    text.push('"');
    text
}

#[cfg_attr(windows, expect(dead_code, reason = "Linux only"))]
fn unit(program: &Path) -> String {
    format!(
        "[Unit]\nDescription=farhand, control between your own devices\nPartOf=graphical-session.target\nAfter=graphical-session.target\n\n[Service]\nExecStart={} --background\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=graphical-session.target\n",
        quoted(program)
    )
}

#[cfg(target_os = "linux")]
mod here {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::unit;
    use crate::lang::tr;
    use crate::sys::hyprland::Line;

    const NAME: &str = "farhand.service";

    fn folder() -> Result<PathBuf, String> {
        dirs::config_dir()
            .map(|folder| folder.join("systemd/user"))
            .ok_or_else(|| tr!("This account has no folder for its settings."))
    }

    /// `systemctl --user enable` makes this link and nothing else.
    fn link(folder: &Path) -> PathBuf {
        folder.join("graphical-session.target.wants").join(NAME)
    }

    fn there(path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    pub fn is_on() -> bool {
        folder().is_ok_and(|folder| there(&link(&folder)))
    }

    /// Something the person has to know, if there is.
    pub fn set(on: bool) -> Result<Option<String>, String> {
        let folder = folder()?;
        let program = crate::sys::program::program()
            .map_err(|error| tr!("farhand can't tell where it is: {why}", why = error))?;
        change(&folder, &program, on).map_err(|error| {
            tr!(
                "{file} can't be changed: {why}",
                file = folder.display(),
                why = error
            )
        })?;
        // Systemd reads its files again by itself at the next login. This is
        // for someone who uses systemctl before that.
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
        Ok((on && !target_is_up()).then(no_target))
    }

    /// What a person has to add when their desktop doesn't tell systemd that
    /// it runs.
    fn no_target() -> String {
        let (file, line) = Line::Start.here();
        tr!(
            "It is set, but this desktop doesn't tell systemd when it starts. Add this line to {file}: {line}",
            file = file,
            line = line
        )
    }

    pub(super) fn change(folder: &Path, program: &Path, on: bool) -> io::Result<()> {
        let link = link(folder);
        if there(&link) {
            fs::remove_file(&link)?;
        }
        let file = folder.join(NAME);
        if !on {
            return match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                Ok(()) | Err(_) => Ok(()),
            };
        }
        if let Some(wants) = link.parent() {
            fs::create_dir_all(wants)?;
        }
        fs::write(&file, unit(program))?;
        std::os::unix::fs::symlink(Path::new("..").join(NAME), link)
    }

    fn target_is_up() -> bool {
        Command::new("systemctl")
            .args(["--user", "--quiet", "is-active", "graphical-session.target"])
            .status()
            .is_ok_and(|status| status.success())
    }
}

#[cfg(windows)]
mod here {
    use windows_registry::CURRENT_USER;

    use crate::lang::tr;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where the Task Manager and the Settings switch such an entry off.
    pub(super) const SWITCHES: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "farhand";

    fn odd(error: impl std::fmt::Display) -> String {
        tr!("Windows didn't take the change: {why}", why = error)
    }

    pub fn is_on() -> bool {
        starts(NAME)
    }

    pub(super) fn starts(name: &str) -> bool {
        let read = |path| CURRENT_USER.options().read().open(path);
        let is_there = read(RUN).is_ok_and(|key| key.get_string(name).is_ok());
        // The first byte is odd for one that is switched off, and a time
        // follows. Most entries have none.
        let switch = read(SWITCHES).and_then(|key| key.get_value(name));
        let is_off = switch.is_ok_and(|switch| switch.first().is_some_and(|byte| byte & 1 != 0));
        is_there && !is_off
    }

    /// Something the person has to know, if there is.
    pub fn set(on: bool) -> Result<Option<String>, String> {
        change(NAME, on).map(|()| None)
    }

    pub(super) fn change(name: &str, on: bool) -> Result<(), String> {
        let key = CURRENT_USER.create(RUN).map_err(odd)?;
        if on {
            let program = std::env::current_exe()
                .map_err(|error| tr!("farhand can't tell where it is: {why}", why = error))?;
            key.set_string(name, format!("\"{}\" --background", program.display()))
                .map_err(odd)?;
        } else if key.get_string(name).is_ok() {
            key.remove_value(name).map_err(odd)?;
        }
        // What was switched here last counts.
        if let Ok(switches) = CURRENT_USER.options().read().write().open(SWITCHES)
            && switches.get_value(name).is_ok()
        {
            switches.remove_value(name).map_err(odd)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "autostart_tests.rs"]
mod tests;
