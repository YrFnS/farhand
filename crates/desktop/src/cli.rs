//! What can be asked for on the command line.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::control::Request;

const HELP: &str = "\
farhand: control your own devices from each other

  farhand                         open the window, or show the one that is open
  farhand --background            start without a window
  farhand connect <device>        look at a paired device
  farhand send <device> <files>   send files and folders
  farhand wake <device>           wake a sleeping PC on this network
  farhand status                  what is connected now
  farhand ids                     each device's whole id, for a relay's list
  farhand stop                    end every session that controls this PC
  farhand quit                    close farhand on this PC
  farhand --help, --version

A device is named as in the window. The start of its name is enough when no
other begins the same way.
";

pub fn help() -> String {
    #[cfg(target_os = "linux")]
    let more = crate::sys::hyprland::help();
    #[cfg(not(target_os = "linux"))]
    let more = "";
    format!("{HELP}{more}")
}

/// Ends the farhand that runs and takes its place. Not for people, so the help
/// doesn't name it.
pub const INSTEAD: &str = "--instead";

/// Not for people either.
#[cfg(target_os = "linux")]
pub const MIND_SCREEN: &str = "mind-screen";
#[cfg(target_os = "linux")]
pub const HOLD_DARK: &str = "hold-dark";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Run the app, or ask the running one to show itself.
    Open {
        background: bool,
        /// Pretend devices, in a `demo` build.
        demo: bool,
        /// In place of the one that runs.
        instead: bool,
    },
    /// For the app that already runs.
    Ask(Request),
    Help,
    Version,
    /// Farhand's own, beside a farhand that has added a screen.
    #[cfg(target_os = "linux")]
    MindScreen,
    /// The same, beside one that keeps the screens dark.
    #[cfg(target_os = "linux")]
    HoldDark,
}

/// `folder` is where relative file names start.
pub fn parse(args: &[OsString], folder: &Path) -> Result<Command, String> {
    let words: Vec<Option<&str>> = args.iter().map(|arg| arg.to_str()).collect();
    let device = |arg: Option<&OsString>| {
        arg.and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| String::from("Say which device. farhand status lists them."))
    };
    match words.as_slice() {
        [Some("--help" | "-h" | "help"), ..] => Ok(Command::Help),
        [Some("--version" | "-V")] => Ok(Command::Version),
        #[cfg(target_os = "linux")]
        [Some(MIND_SCREEN)] => Ok(Command::MindScreen),
        #[cfg(target_os = "linux")]
        [Some(HOLD_DARK)] => Ok(Command::HoldDark),
        [Some("stop")] => Ok(Command::Ask(Request::Stop)),
        [Some("quit")] => Ok(Command::Ask(Request::Quit)),
        [Some("status")] => Ok(Command::Ask(Request::Status)),
        [Some("ids")] => Ok(Command::Ask(Request::Ids)),
        [Some(verb @ ("connect" | "wake")), rest @ ..] => {
            if rest.len() > 1 {
                return Err(format!(
                    "farhand {verb} takes one device. Put quotes around a name with a space in it."
                ));
            }
            let device = device(args.get(1))?;
            Ok(Command::Ask(if *verb == "wake" {
                Request::Wake { device }
            } else {
                Request::Connect { device }
            }))
        }
        [Some("send"), ..] => {
            let device = device(args.get(1))?;
            let paths: Vec<PathBuf> = args.iter().skip(2).map(|arg| folder.join(arg)).collect();
            if paths.is_empty() {
                return Err("Say which files to send.".into());
            }
            Ok(Command::Ask(Request::Send { device, paths }))
        }
        flags => {
            let mut background = false;
            let mut demo = false;
            let mut instead = false;
            for flag in flags {
                match flag {
                    Some("--background") => background = true,
                    Some(INSTEAD) => instead = true,
                    Some("--demo") if cfg!(feature = "demo") => demo = true,
                    Some(other) => {
                        return Err(format!("farhand doesn't know {other}. Try farhand --help."));
                    }
                    None => return Err("That isn't text. Try farhand --help.".into()),
                }
            }
            Ok(Command::Open {
                background,
                demo,
                instead,
            })
        }
    }
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
