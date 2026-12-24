//! Tells of errors and files while nobody looks at the main window.

use std::time::Duration;

use farhand_core::{Direction, TransferState, TransferStatus};
use i_slint_backend_winit::WinitWindowAccessor;
use slint::{ComponentHandle, Timer};

use super::{App, post};
use crate::sys::notify;
use crate::words;

/// Files that end this soon after another are told of together.
const TOGETHER: Duration = Duration::from_millis(1500);

/// What ended since the last word on it.
#[derive(Default)]
pub struct News {
    files: Vec<TransferStatus>,
    timer: Timer,
}

impl App {
    /// Whether the person looks at the main window, which says everything
    /// itself.
    fn is_seen(&self) -> bool {
        self.main.as_ref().is_some_and(|main| {
            let focus = main
                .window()
                .with_winit_window(winit::window::Window::has_focus);
            focus.unwrap_or(false)
        })
    }

    pub(super) fn tell(&self, title: String, text: String) {
        if self.prefs.notify && !self.is_seen() {
            notify::show(title, text);
        }
    }

    pub(super) fn file_ended(&mut self, status: &TransferStatus) {
        let is_news = match (&status.state, status.direction) {
            (TransferState::Running, _) | (TransferState::Done(_), Direction::Sending) => false,
            (TransferState::Done(_), Direction::Receiving) | (TransferState::Failed(_), _) => true,
        };
        if !is_news {
            return;
        }
        self.news.files.push(status.clone());
        self.news
            .timer
            .start(slint::TimerMode::SingleShot, TOGETHER, || {
                post(App::tell_of_files);
            });
    }

    fn tell_of_files(&mut self) {
        let mut files = std::mem::take(&mut self.news.files);
        while let Some(first) = files.first() {
            let device = first.device;
            let these: Vec<_> = files.extract_if(.., |file| file.device == device).collect();
            let name = self.name_of(device);
            let text = words::files_ended(&these);
            self.tell(name, text);
        }
    }
}
