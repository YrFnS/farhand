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
    use crate::sys::hyprland::Line;

    const NAME: &str = "farhand.service";

    fn folder() -> Result<PathBuf, String> {
        dirs::config_dir()
            .map(|folder| folder.join("systemd/user"))
            .ok_or_else(|| "This account has no folder for its settings.".into())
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
        let program = std::env::current_exe()
            .map_err(|error| format!("farhand can't tell where it is: {error}"))?;
        change(&folder, &program, on)
            .map_err(|error| format!("{} can't be changed: {error}", folder.display()))?;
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
        format!(
            "It is set, but this desktop doesn't tell systemd when it starts. Add this line to {file}: {line}"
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

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where the Task Manager and the Settings switch such an entry off.
    const SWITCHES: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "farhand";

    fn odd(error: impl std::fmt::Display) -> String {
        format!("Windows didn't take the change: {error}")
    }

    pub fn is_on() -> bool {
        starts(NAME)
    }

    fn starts(name: &str) -> bool {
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

    fn change(name: &str, on: bool) -> Result<(), String> {
        let key = CURRENT_USER.create(RUN).map_err(odd)?;
        if on {
            let program = std::env::current_exe()
                .map_err(|error| format!("farhand can't tell where it is: {error}"))?;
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

    #[cfg(test)]
    #[test]
    fn a_switch_in_the_task_manager_counts() {
        use windows_registry::Type;

        let name = "farhand-test";
        change(name, true).unwrap();
        assert!(starts(name));
        let switches = CURRENT_USER.create(SWITCHES).unwrap();
        for (first, on) in [(3, false), (2, true)] {
            let switch = [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
            switches.set_bytes(name, Type::Bytes, &switch).unwrap();
            assert_eq!(starts(name), on);
        }
        switches
            .set_bytes(name, Type::Bytes, &[3, 0, 0, 0])
            .unwrap();
        change(name, true).unwrap();
        assert!(starts(name));
        change(name, false).unwrap();
        assert!(!starts(name));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_unit_runs_the_program_it_names() {
        let text = unit(Path::new("/opt/my \"apps\"/100%/farhand"));
        assert!(text.contains("ExecStart=\"/opt/my \\\"apps\\\"/100%%/farhand\" --background\n"));
    }

    #[test]
    fn it_can_be_turned_on_and_off_again() {
        let folder = std::env::temp_dir().join(format!("farhand-unit-{}", std::process::id()));
        let program = Path::new("/usr/bin/farhand");
        fs::create_dir_all(&folder).unwrap();
        here::change(&folder, program, false).unwrap();
        for _ in 0..2 {
            here::change(&folder, program, true).unwrap();
        }
        let link = folder.join("graphical-session.target.wants/farhand.service");
        assert_eq!(fs::read_to_string(&link).unwrap(), unit(program));
        here::change(&folder, program, false).unwrap();
        assert!(!link.exists() && !folder.join("farhand.service").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
