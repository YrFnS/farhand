//! Sleep, restart and lock, asked of the service that the person's own menu
//! asks.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use farhand_proto::PowerAct;

use crate::hyprland::is_locked;
use crate::place::Place;

pub fn power(act: PowerAct) -> Result<()> {
    let verb = match act {
        PowerAct::Sleep => "suspend",
        PowerAct::Restart => "reboot",
    };
    ask_one(&ASKED, verb)
}

/// Without systemd it is elogind that a desktop asks, and its `loginctl` takes
/// the same words.
const ASKED: [&str; 2] = ["systemctl", "loginctl"];

/// Asks the first of `programs` that is there.
fn ask_one(programs: &[&str], verb: &str) -> Result<()> {
    for program in programs {
        // Nobody is here to type a password for it.
        let asked = Command::new(program)
            .args([verb, "--no-ask-password"])
            .stdin(Stdio::null())
            .output();
        let why = match asked {
            Ok(answer) if answer.status.success() => return Ok(()),
            Ok(answer) => String::from_utf8_lossy(&answer.stderr).trim().to_owned(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => error.to_string(),
        };
        return Err(Error::NotAllowed(format!("That PC said no: {why}")));
    }
    Err(Error::Unsupported(
        "That PC has neither systemd nor elogind, which farhand asks to sleep or restart.".into(),
    ))
}

/// Tells the session to lock itself, which hypridle and the like listen for.
/// Nothing says whether one did.
pub fn lock() {
    start(Command::new("loginctl").arg("lock-session"));
}

/// Nothing happens where there is no such program.
fn start(program: &mut Command) {
    let started = program
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = started {
        // Waited for elsewhere, so that no dead process is left behind.
        std::thread::spawn(move || child.wait());
    }
}

/// How long whoever listens for the wish to lock takes for it on a busy PC.
const LISTENS: Duration = Duration::from_secs(2);
/// How long a lock screen that farhand starts takes until it locks.
const COMES_UP: Duration = Duration::from_secs(5);
/// Locked is what a desktop is once the lock screen has asked for it. Until
/// that has drawn itself, or for a second at most, Hyprland goes on showing
/// what was there before.
const DRAWS: Duration = Duration::from_millis(1200);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// Lock screens for Hyprland and the like, for a session in which nothing
/// listens for the wish to lock it.
const LOCKERS: [&str; 2] = ["hyprlock", "swaylock"];

/// Without one the PC might not be locked in the end.
pub fn can_lock() -> Result<()> {
    locker().map(|_| ()).ok_or_else(|| {
        Error::Unsupported(
            "That PC has no lock screen that farhand can start, so it would be open after a dark \
             screen. Install hyprlock or swaylock there."
                .into(),
        )
    })
}

fn locker() -> Option<&'static str> {
    let path = std::env::var_os("PATH")?;
    let there = |locker: &&str| std::env::split_paths(&path).any(|at| at.join(locker).is_file());
    LOCKERS.into_iter().find(there)
}

/// Locks the session as [`lock`] does, and returns once its lock screen can be
/// seen. Where nothing did it, it starts one itself. False where it isn't
/// locked, or where nobody says so.
pub fn lock_for_sure(place: &Place) -> bool {
    // Sway and an old Hyprland never say it.
    let locked = || place.hyprland.as_deref().and_then(is_locked) == Some(true);
    if !locked() {
        lock();
        if !within(LISTENS, locked) {
            if let Some(locker) = locker() {
                start_locker(locker, place);
            }
            within(COMES_UP, locked);
        }
    }
    sleep(DRAWS);
    locked()
}

fn start_locker(locker: &str, place: &Place) {
    // In a scope of its own, or systemd would end it together with farhand's
    // service. A second one does nothing where the first has locked.
    let starts = "systemd-run --user --scope --quiet --collect \"$0\" || exec \"$0\"";
    let mut shell = Command::new("sh");
    shell.args(["-c", starts, locker]);
    shell.env("WAYLAND_DISPLAY", &place.wayland);
    let socket = place.hyprland.as_deref();
    let instance = socket.and_then(Path::parent).and_then(Path::file_name);
    shell.envs(instance.map(|name| ("HYPRLAND_INSTANCE_SIGNATURE", name)));
    // It has to stay when whoever starts it is told to end.
    start(shell.process_group(0));
}

fn within(most: Duration, happens: impl Fn() -> bool) -> bool {
    let end = Instant::now() + most;
    while Instant::now() < end {
        if happens() {
            return true;
        }
        sleep(LOOK_AGAIN);
    }
    false
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
