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

/// Whether there is such a program.
fn start(program: &mut Command) -> bool {
    let started = program
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            // Waited for elsewhere, so that no dead process is left behind.
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// How long a lock screen takes to come up on a busy PC.
const COMES_UP: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// Lock screens for Hyprland and the like, for a session in which nothing
/// listens for the wish to lock it.
const LOCKERS: [&str; 2] = ["hyprlock", "swaylock"];

/// Locks the session as [`lock`] does, and returns once it is locked. Where
/// nothing did it, it starts a lock screen itself.
pub fn lock_for_sure(place: &Place) {
    let Some(socket) = &place.hyprland else {
        lock();
        // Nobody tells whether it is.
        return sleep(COMES_UP);
    };
    if is_locked(socket) == Some(true) {
        return;
    }
    lock();
    if comes_up(socket) {
        return;
    }
    let instance = socket.parent().and_then(Path::file_name);
    let started = LOCKERS.iter().any(|locker| {
        let mut locker = Command::new(locker);
        locker.env("WAYLAND_DISPLAY", &place.wayland);
        locker.envs(instance.map(|name| ("HYPRLAND_INSTANCE_SIGNATURE", name)));
        // It has to stay when whoever starts it is told to end.
        start(locker.process_group(0))
    });
    if started {
        comes_up(socket);
    }
}

/// True also where Hyprland is too old to say so.
fn comes_up(socket: &Path) -> bool {
    let end = Instant::now() + COMES_UP;
    let mut said = None;
    while Instant::now() < end {
        said = is_locked(socket);
        if said == Some(true) {
            break;
        }
        sleep(LOOK_AGAIN);
    }
    said != Some(false)
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
