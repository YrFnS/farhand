//! Keeps this PC's screens dark, from a program of its own. So they light up
//! when it crashes, and this PC is locked when farhand does.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use farhand_platform::{Darkness, Error, OnLight, Result};

use crate::backend::{black_out, lock};

/// The first line of the program that holds them, once they are dark. In its
/// place, or later, it says why they aren't.
const DARK: &str = "dark";
/// To light them and lock nothing. The end of its input means both.
const LIGHT: &str = "light";
/// A lock screen takes a moment to come up. The other program goes on without
/// farhand, should it take longer.
const PATIENCE: Duration = Duration::from_secs(10);
const LOOK_AGAIN: Duration = Duration::from_millis(10);

/// Farhand's end of it.
pub struct Holder {
    program: Child,
    input: Option<ChildStdin>,
    /// Whatever it does now, it was told to.
    over: Arc<AtomicBool>,
}

impl Holder {
    /// `program` is one that calls [`hold`]. The screens are dark when this
    /// returns.
    pub fn start(program: &mut Command, on_light: OnLight) -> Result<Self> {
        let failed = |e: std::io::Error| Error::Failed(format!("It can't be made dark: {e}."));
        let mut program = program
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let mut says = BufReader::new(program.stdout.take().ok_or_else(silence)?);
        let holder = Self {
            input: program.stdin.take(),
            program,
            over: Arc::default(),
        };
        match line(&mut says) {
            Some(first) if first == DARK => {}
            Some(why) => return Err(Error::Failed(why)),
            None => return Err(silence()),
        }
        let over = Arc::clone(&holder.over);
        thread::Builder::new()
            .name("farhand-dark".into())
            .spawn(move || {
                let why = line(&mut says);
                if !over.load(Ordering::Acquire) {
                    // It has done so itself, unless it was killed.
                    let locked = lock();
                    let killed =
                        || format!("What kept that screen dark has ended. {}", then(locked));
                    on_light(Error::Lost(why.unwrap_or_else(killed)));
                }
            })
            .map_err(failed)?;
        Ok(holder)
    }
}

impl Holder {
    /// Closes its input, and waits until it is done.
    fn finish(&mut self) {
        self.over.store(true, Ordering::Release);
        self.input = None;
        let end = Instant::now() + PATIENCE;
        while matches!(self.program.try_wait(), Ok(None)) && Instant::now() < end {
            thread::sleep(LOOK_AGAIN);
        }
    }
}

impl Darkness for Holder {
    fn light(mut self: Box<Self>) {
        // One that is gone has lit them already.
        self.over.store(true, Ordering::Release);
        if let Some(input) = &mut self.input {
            _ = writeln!(input, "{LIGHT}");
        }
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        self.finish();
    }
}

fn silence() -> Error {
    Error::Lost("What keeps that screen dark has ended.".into())
}

/// For whoever sees it from afar.
fn then(locked: bool) -> &'static str {
    if locked {
        "That PC was locked."
    } else {
        "It may not be locked."
    }
}

fn line(says: &mut impl BufRead) -> Option<String> {
    let mut line = String::new();
    says.read_line(&mut line).ok()?;
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

enum Word {
    Light,
    End,
    Lit(Error),
}

/// The other program: holds the screens dark until its input says otherwise
/// or ends, as it does when farhand is gone.
pub fn hold(input: impl Read + Send + 'static, mut says: impl Write) {
    let (told, hears) = channel();
    let lit = told.clone();
    // Nobody hears these any more once it is over.
    let dark = black_out(Box::new(move |why| _ = lit.send(Word::Lit(why))));
    let dark = match dark {
        Ok(dark) => dark,
        Err(why) => {
            _ = writeln!(says, "{why}");
            return;
        }
    };
    if writeln!(says, "{DARK}")
        .and_then(|()| says.flush())
        .is_err()
    {
        // Farhand is gone already.
        lock();
        return;
    }
    thread::spawn(move || {
        let word = match line(&mut BufReader::new(input)) {
            Some(word) if word == LIGHT => Word::Light,
            _ => Word::End,
        };
        _ = told.send(word);
    });
    // Locked first in either case, while they still are dark.
    match hears.recv() {
        Ok(Word::Light) => {}
        Ok(Word::End) | Err(_) => _ = lock(),
        Ok(Word::Lit(why)) => {
            let locked = lock();
            _ = writeln!(says, "{why} {}", then(locked));
        }
    }
    drop(dark);
}
