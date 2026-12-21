//! Phase 0 speed test, PC side. Throwaway code: it answers one question, how
//! long a tap on the phone takes to come back as a changed picture.
//!
//! The PC shows a full-screen pattern that changes on every click. The phone
//! taps, this program clicks for real, the screen is captured, encoded and
//! sent, and the phone notes when the changed frame reached its display.

mod encoder;
mod flash;
mod flv;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;
mod protocol;
mod selftest;
mod server;
mod tap;

use std::sync::Arc;
use std::{process, thread};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const HELP: &str = "\
phase0-pc [options]
  --self-test      no phone: measure this PC alone, print the numbers, exit
  --look           no pattern and no clicks: the phone only watches the desktop
  --fps N          frames per second (60)
  --mbps N         video bitrate in megabits (20)
  --screen NAME    Hyprland monitor name, or Windows screen number (first one)
  --encoder NAME   an ffmpeg H.264 encoder, when the automatic choice is wrong
  --port N         TCP port (47800)
The test is not encrypted: use it on your home network only.";

#[derive(Clone, Debug)]
pub struct Options {
    pub self_test: bool,
    pub look: bool,
    pub fps: u32,
    pub mbps: u32,
    pub screen: Option<String>,
    pub encoder: Option<String>,
    pub port: u16,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options> {
    let mut o = Options {
        self_test: false,
        look: false,
        fps: 60,
        mbps: 20,
        screen: None,
        encoder: None,
        port: 47800,
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--self-test" => o.self_test = true,
            "--look" => o.look = true,
            "--fps" => o.fps = value()?.parse()?,
            "--mbps" => o.mbps = value()?.parse()?,
            "--screen" => o.screen = Some(value()?),
            "--encoder" => o.encoder = Some(value()?),
            "--port" => o.port = value()?.parse()?,
            "--help" | "-h" => {
                println!("{HELP}");
                process::exit(0);
            }
            other => return Err(format!("unknown option {other}\n{HELP}").into()),
        }
    }
    if o.self_test && o.look {
        return Err("--self-test needs the pattern, so it can't run with --look".into());
    }
    Ok(o)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("phase0-pc: {error}");
        process::exit(1);
    }
}

fn run() -> Result<()> {
    let options = parse(std::env::args().skip(1))?;
    let taps = Arc::new(tap::Taps::default());
    let server = server::Server::open(options.clone(), taps.clone())?;
    if options.look {
        return server.serve();
    }
    let code = server.code();
    thread::spawn(move || {
        if let Err(error) = server.serve() {
            eprintln!("phase0-pc: {error}");
            process::exit(1);
        }
    });
    if options.self_test {
        let options = options.clone();
        thread::spawn(move || {
            let failed = selftest::run(&options, code).inspect_err(|e| eprintln!("self-test: {e}"));
            process::exit(i32::from(failed.is_err()));
        });
    }
    flash::run(taps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(line: &str) -> Result<Options> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn options_have_defaults_and_can_be_set() {
        let o = options("").unwrap();
        assert_eq!((o.fps, o.mbps, o.port), (60, 20, 47800));
        let o = options("--fps 30 --screen eDP-1 --look").unwrap();
        assert_eq!(
            (o.fps, o.screen.as_deref(), o.look),
            (30, Some("eDP-1"), true)
        );
    }

    #[test]
    fn bad_options_are_refused() {
        assert!(options("--fps").is_err());
        assert!(options("--fps many").is_err());
        assert!(options("--nope").is_err());
        assert!(options("--look --self-test").is_err());
    }
}
