//! Sleep, restart and lock, asked of the service that the person's own menu
//! asks.

use std::io;
use std::process::{Command, Stdio};

use farhand_platform::{Error, Result};
use farhand_proto::PowerAct;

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
    let asked = Command::new("loginctl")
        .arg("lock-session")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = asked {
        // Waited for elsewhere, so that no dead process is left behind.
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
