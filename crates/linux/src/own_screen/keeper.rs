//! Keeps the phone's screen as it is to be while Hyprland goes on: a reload
//! of its settings forgets the shape, and windows open that are too large.

use std::io::{BufRead, BufReader};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use farhand_platform::Result;
use farhand_proto::ScreenShape;

use super::NAME;
use super::floating::fit;
use super::orders::{Hyprland, Order};
use crate::hyprland::is_there;

/// How soon to listen again after Hyprland hung up.
const AGAIN: Duration = Duration::from_secs(1);

/// It stops when this is dropped.
pub struct Keeper {
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    shape: ScreenShape,
    ended: bool,
    /// What the thread listens on. Closing it wakes the thread.
    news: Option<UnixStream>,
}

/// What a line of Hyprland's news asks for.
#[derive(Debug, PartialEq, Eq)]
enum News {
    Reloaded,
    /// This window is new here, or floats now.
    Window(String),
    /// It is on the phone's screen now, with all its windows.
    Scratchpad,
}

fn read(line: &str) -> Option<News> {
    let (what, about) = line.trim_end().split_once(">>")?;
    match what {
        "configreloaded" => Some(News::Reloaded),
        "openwindow" | "changefloatingmode" | "movewindowv2" => {
            let window = about.split(',').next()?;
            Some(News::Window(format!("0x{window}")))
        }
        "activespecial" => {
            // Without a name, one closed.
            let (name, screen) = about.rsplit_once(',')?;
            (screen == NAME && !name.is_empty()).then_some(News::Scratchpad)
        }
        _ => None,
    }
}

impl Keeper {
    pub fn start(hyprland: Hyprland, shape: ScreenShape) -> std::io::Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            shape,
            ended: false,
            news: None,
        }));
        let kept = shared.clone();
        let thread = thread::Builder::new()
            .name("own-screen".into())
            .spawn(move || keep(&hyprland, &kept))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    pub fn reshape(&self, shape: ScreenShape) {
        lock(&self.shared).shape = shape;
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        let mut shared = lock(&self.shared);
        shared.ended = true;
        if let Some(news) = &shared.news {
            _ = news.shutdown(Shutdown::Both);
        }
        drop(shared);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            _ = thread.join();
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Listens, and says whether to go on.
fn listen(shared: &Mutex<Shared>, news: &Path) -> Option<UnixStream> {
    let stream = UnixStream::connect(news).ok()?;
    let kept = stream.try_clone().ok()?;
    let mut shared = lock(shared);
    if shared.ended {
        return None;
    }
    shared.news = Some(kept);
    Some(stream)
}

fn keep(hyprland: &Hyprland, shared: &Mutex<Shared>) {
    let news = hyprland.socket.with_file_name(".socket2.sock");
    loop {
        if let Some(stream) = listen(shared, &news) {
            for line in BufReader::new(stream)
                .split(b'\n')
                .map_while(|line| line.ok())
            {
                let Some(news) = read(&String::from_utf8_lossy(&line)) else {
                    continue;
                };
                // What Hyprland has no time for now comes with its next news.
                _ = follow(hyprland, shared, &news);
            }
        }
        if lock(shared).ended || !is_there(&hyprland.socket) {
            return;
        }
        thread::park_timeout(AGAIN);
    }
}

fn follow(hyprland: &Hyprland, shared: &Mutex<Shared>, news: &News) -> Result<()> {
    match news {
        News::Reloaded => {
            // Held until Hyprland has it, or it could undo a newer shape.
            let shared = lock(shared);
            let shape = shared.shape;
            hyprland.order(&Order::Shape(NAME, shape))?;
            drop(shared);
            super::wait(hyprland, &shape)?;
            fit(hyprland, None)
        }
        News::Window(window) => fit(hyprland, Some(window)),
        News::Scratchpad => fit(hyprland, None),
    }
}

#[cfg(test)]
#[path = "keeper_tests.rs"]
mod tests;
