//! Throwaway test for `docs/windows-service.md`: what may a Windows service do
//! on the sign-in and the lock screen? It has no way in from the network.
#![cfg(windows)]

mod hands;
mod helper;
mod launch;
mod network;
mod picture;
mod report;
mod service;
mod sign;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        // What Windows starts, as LocalSystem.
        ["service"] => service::run(),
        // What the service starts, in the session at the PC's own screen.
        ["helper"] => helper::run(),
        // For an ordinary program: five seconds of the ordinary desktop,
        // without a single key, and one question to the router.
        ["here"] => helper::here().inspect(|()| network::watch()),
        _ => {
            println!("Use trial.ps1. This program alone can only do: farhand-trial here");
            Ok(())
        }
    };
    if let Err(why) = done {
        report::say(&format!("{} ended: {why}", words.join(" ")));
        std::process::exit(1);
    }
}
