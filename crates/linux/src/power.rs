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
    // Nobody is here to type a password for it.
    let asked = Command::new("systemctl")
        .args([verb, "--no-ask-password"])
        .stdin(Stdio::null())
        .output();
    let why = match asked {
        Ok(answer) if answer.status.success() => return Ok(()),
        Ok(answer) => String::from_utf8_lossy(&answer.stderr).trim().to_owned(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(Error::Unsupported(
                "That PC has no systemd, which farhand asks to sleep or restart.".into(),
            ));
        }
        Err(error) => error.to_string(),
    };
    Err(Error::NotAllowed(format!("That PC said no: {why}")))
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
