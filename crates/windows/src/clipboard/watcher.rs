use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{JoinHandle, ThreadId};
use std::time::Duration;

use farhand_platform::{Clipboard, Error, OnClipboard, Result};
use farhand_proto::ClipboardContent;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, GetClipboardOwner, GetClipboardSequenceNumber,
    RemoveClipboardFormatListener,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    PostMessageW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_TIMER,
};
use windows::core::w;

use super::access::{Item, Named, Open};
use super::content::{Raw, file_items, items};
use crate::errors::failed;

/// Programs put several kinds on the clipboard one after the other, and
/// Windows reports each. This lets them finish.
const SETTLE_MS: u32 = 25;
/// Waited when a program doesn't let go of the clipboard, so many times.
const RETRY_MS: u32 = 500;
const RETRIES: u32 = 6;
/// The program that copied last may hang while the clipboard is read. Nobody
/// should hang with it.
const PATIENCE: Duration = Duration::from_secs(3);

const WAKE: u32 = WM_APP;
const TIMER: usize = 1;

enum Command {
    Put(Vec<Item>, SyncSender<Result<()>>),
    Stop,
}

type Watching = Mutex<Option<Arc<OnClipboard>>>;

/// Windows' clipboard. Kept for as long as the app runs.
pub struct WindowsClipboard {
    commands: Mutex<Sender<Command>>,
    window: Window,
    named: Named,
    watching: Arc<Watching>,
    thread: Option<JoinHandle<()>>,
}

/// Which window, for messages from other threads.
#[derive(Clone, Copy)]
struct Window(HWND);

// SAFETY: a window's handle is a number that means the same on every thread,
// and here it is only used to post messages, which any thread may do.
unsafe impl Send for Window {}
// SAFETY: as above.
unsafe impl Sync for Window {}

impl Window {
    fn wake(self) {
        // SAFETY: takes numbers. It fails when the window is gone.
        _ = unsafe { PostMessageW(Some(self.0), WAKE, WPARAM(0), LPARAM(0)) };
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    // What is behind these locks is only ever replaced whole.
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl WindowsClipboard {
    /// Copies larger than `max_bytes` are not reported.
    pub fn open(max_bytes: usize) -> Result<Self> {
        let (commands, incoming) = channel();
        let (opened, ready) = sync_channel(1);
        let watching = Arc::new(Watching::default());
        let named = Named::register();
        let watcher = Watcher {
            window: Window(HWND::default()),
            named,
            max_bytes,
            watching: Arc::clone(&watching),
            commands: incoming,
            last_read: 0,
            tries: 0,
        };
        let thread = std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || watcher.run(&opened))
            .map_err(|e| Error::Failed(format!("the clipboard thread did not start: {e}")))?;
        let window = ready.recv().unwrap_or_else(|_| Err(gone()))?;
        Ok(Self {
            commands: Mutex::new(commands),
            window,
            named,
            watching,
            thread: Some(thread),
        })
    }

    fn command(&self, command: Command) -> Result<()> {
        lock(&self.commands).send(command).map_err(|_| gone())?;
        self.window.wake();
        Ok(())
    }

    fn watcher(&self) -> Option<ThreadId> {
        self.thread.as_ref().map(|thread| thread.thread().id())
    }
}

fn gone() -> Error {
    Error::Failed("the clipboard thread stopped".into())
}

impl Clipboard for WindowsClipboard {
    fn watch(&self, on_change: OnClipboard) -> Result<()> {
        *lock(&self.watching) = Some(Arc::new(on_change));
        Ok(())
    }

    fn set(&self, content: &ClipboardContent) -> Result<()> {
        if content.is_empty() {
            return Ok(());
        }
        self.offer(items(content, &self.named)?)
    }

    fn set_files(&self, files: &[PathBuf]) -> Result<()> {
        self.offer(file_items(files)?)
    }
}

impl WindowsClipboard {
    fn offer(&self, items: Vec<Item>) -> Result<()> {
        if self.watcher() == Some(std::thread::current().id()) {
            // Called from `on_change`. Waiting for this thread would be
            // waiting for ourselves.
            return Open::new(self.window.0)?.put(items);
        }
        let (answer, done) = sync_channel(1);
        self.command(Command::Put(items, answer))?;
        done.recv_timeout(PATIENCE).unwrap_or_else(|_| {
            Err(Error::Failed(
                "another program holds the clipboard and doesn't answer".into(),
            ))
        })
    }
}

impl Drop for WindowsClipboard {
    fn drop(&mut self) {
        let stopping = self.command(Command::Stop);
        let ourselves = self.watcher() == Some(std::thread::current().id());
        // Not waited for if it has gone, or if this is that very thread. It
        // would be kept from ending by a hung program, but not for ever.
        if let Some(thread) = self.thread.take()
            && stopping.is_ok()
            && !ourselves
        {
            _ = thread.join();
        }
    }
}

/// Everything that belongs to the thread with the window.
struct Watcher {
    window: Window,
    named: Named,
    max_bytes: usize,
    watching: Arc<Watching>,
    commands: Receiver<Command>,
    /// Windows' count of changes at the last read.
    last_read: u32,
    /// How often the last change couldn't be read yet.
    tries: u32,
}

impl Watcher {
    fn run(mut self, opened: &SyncSender<Result<Window>>) {
        match open_window() {
            Ok(window) => self.window = window,
            Err(why) => {
                _ = opened.send(Err(why));
                return;
            }
        }
        _ = opened.send(Ok(self.window));
        self.listen();
        // SAFETY: this thread made the window, and it is still there.
        unsafe {
            _ = RemoveClipboardFormatListener(self.window.0);
            _ = DestroyWindow(self.window.0);
        }
    }

    fn listen(&mut self) {
        let mut message = MSG::default();
        loop {
            // SAFETY: the pointer is to a live message, which the call fills.
            // Messages other programs send, not post, are answered inside it.
            let got = unsafe { GetMessageW(&raw mut message, None, 0, 0) };
            // 0 is the message to quit and -1 a failure.
            if got.0 <= 0 {
                return;
            }
            match message.message {
                WM_CLIPBOARDUPDATE => {
                    self.tries = 0;
                    self.read_in(SETTLE_MS);
                }
                WM_TIMER => self.read(),
                WAKE => {
                    while let Ok(command) = self.commands.try_recv() {
                        match command {
                            Command::Put(items, answer) => _ = answer.send(self.put(items)),
                            Command::Stop => return,
                        }
                    }
                }
                // SAFETY: the message is as `GetMessageW` gave it.
                _ => _ = unsafe { DispatchMessageW(&raw const message) },
            }
        }
    }

    fn put(&self, items: Vec<Item>) -> Result<()> {
        Open::new(self.window.0)?.put(items)
    }

    /// Starts the wait over if one is running.
    fn read_in(&self, wait: u32) {
        // SAFETY: the window is this thread's own, and without a function to
        // call the timer posts a message.
        unsafe { SetTimer(Some(self.window.0), TIMER, wait, None) };
    }

    fn read(&mut self) {
        // SAFETY: the timer belongs to this thread's own window.
        _ = unsafe { KillTimer(Some(self.window.0), TIMER) };
        let Some(on_change) = lock(&self.watching).clone() else {
            return;
        };
        // SAFETY: neither call takes anything. The first fails when nobody
        // owns the clipboard.
        let (owner, count) = unsafe { (GetClipboardOwner(), GetClipboardSequenceNumber()) };
        // What farhand put there itself needn't come back.
        if owner.is_ok_and(|owner| owner == self.window.0) || count == self.last_read {
            return;
        }
        let Ok(open) = Open::new(self.window.0) else {
            self.tries += 1;
            if self.tries <= RETRIES {
                self.read_in(RETRY_MS);
            }
            return;
        };
        if open.is_secret(&self.named) {
            self.last_read = count;
            return;
        }
        let raw = Raw::read(&open, &self.named, self.max_bytes);
        drop(open);
        self.last_read = count;
        if let Some(copied) = raw.copied(self.max_bytes) {
            on_change(copied);
        }
    }
}

fn open_window() -> Result<Window> {
    // "Static" is a class every process has. A window under `HWND_MESSAGE` is
    // never shown and gets only what is meant for it.
    // SAFETY: the names are constants, and the rest is numbers.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("Static"),
            w!("farhand clipboard"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    }
    .map_err(|e| failed("there is no window for the clipboard", &e))?;
    // SAFETY: the window was just made, by this thread.
    unsafe { AddClipboardFormatListener(window) }
        .map_err(|e| failed("Windows won't report copies", &e))?;
    Ok(Window(window))
}
