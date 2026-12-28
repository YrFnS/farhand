//! farhand for Windows and Linux: the windows, the tray, the command line,
//! and the only place where the core meets a PC's own parts.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(
    windows,
    allow(
        clippy::missing_const_for_thread_local,
        reason = "on this target it also reports the ones that are const"
    )
)]

mod app;
mod backend;
mod backoff;
mod cli;
mod codec;
mod control;
mod files;
mod icon;
mod input;
mod lang;
mod net;
mod options;
mod prefs;
mod shell;
mod sound;
mod sys;
mod viewer;
mod words;

#[allow(
    clippy::all,
    clippy::wildcard_enum_match_arm,
    clippy::unwrap_used,
    clippy::undocumented_unsafe_blocks,
    clippy::todo,
    reason = "Slint's compiler wrote it"
)]
mod windows_made {
    slint::include_modules!();
}
use windows_made::*;

use std::io::Write;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use cli::Command;
use control::{Answer, Instance, Request};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(windows)]
    if args.first().is_some_and(|first| first != cli::HOLD_DARK) {
        sys::console::attach();
    }
    let folder = std::env::current_dir().unwrap_or_default();
    match cli::parse(&args, &folder).and_then(run) {
        Ok(text) => {
            if !text.is_empty() {
                // Whoever reads this may have stopped listening.
                let _ = writeln!(std::io::stdout(), "{}", text.trim_end());
            }
            ExitCode::SUCCESS
        }
        Err(text) => {
            eprintln!("{text}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<String, String> {
    match command {
        Command::Help => Ok(cli::help()),
        #[cfg(target_os = "linux")]
        Command::MindScreen => {
            sys::signals::ignore();
            farhand_linux::mind_screen(std::io::stdin().lock());
            Ok(String::new())
        }
        Command::HoldDark => {
            #[cfg(target_os = "linux")]
            sys::signals::ignore();
            sys::dark::hold(std::io::stdin(), std::io::stdout());
            Ok(String::new())
        }
        Command::Version => Ok(format!("farhand {}", env!("CARGO_PKG_VERSION"))),
        Command::Ask(request) => match control::ask(&request)? {
            Some(answer) => told(answer),
            // Nobody can be controlling this PC then.
            None if matches!(request, Request::Stop | Request::Quit) => {
                Ok("farhand isn't running.".into())
            }
            None => Err("farhand isn't running. Start it with: farhand --background".into()),
        },
        Command::Open {
            background,
            demo,
            instead: true,
        } => open(replace()?, background, demo).map(|()| String::new()),
        Command::Open {
            background, demo, ..
        } => match Instance::claim()? {
            Some(instance) => open(instance, background, demo).map(|()| String::new()),
            None if background => Ok("farhand runs already.".into()),
            None => control::ask(&Request::Show)?.map_or_else(
                || Err("Another farhand is starting or closing. Try again.".into()),
                told,
            ),
        },
    }
}

/// Ends the farhand that runs. It says goodbye to its sessions first.
fn replace() -> Result<Instance, String> {
    control::ask(&Request::Quit)?;
    for _ in 0..100 {
        // An error, too, while it is closing.
        if let Ok(Some(instance)) = Instance::claim() {
            return Ok(instance);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("The farhand that runs doesn't end. Quit it, and start farhand again.".into())
}

#[cfg(windows)]
fn open(instance: Instance, background: bool, demo: bool) -> Result<(), String> {
    sys::restart::after_a_fault(sys::autostart::is_on());
    sys::restart::guarded(|| app::run(instance, background, demo), app::let_go)
}

/// Systemd brings it back after a crash.
#[cfg(target_os = "linux")]
fn open(instance: Instance, background: bool, demo: bool) -> Result<(), String> {
    app::run(instance, background, demo)
}

fn told(answer: Answer) -> Result<String, String> {
    if answer.ok {
        Ok(answer.text)
    } else {
        Err(answer.text)
    }
}
