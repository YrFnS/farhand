//! While this PC is controlled: the strip that says so, and the question
//! before it.

use std::time::{Duration, Instant};

use farhand_core::ApprovalId;
use i_slint_backend_winit::WinitWindowAccessor;
use slint::{CloseRequestResponse, ComponentHandle, PlatformError};

use super::strip::Shown;
use super::{App, post};
use crate::Approval;
use crate::shell::{Role, with_role};

struct Question {
    id: ApprovalId,
    name: String,
    until: Instant,
    seconds: u32,
}

#[derive(Default)]
pub struct Hosting {
    strip: Option<Shown>,
    questions: Vec<Question>,
    window: Option<Approval>,
}

impl Hosting {
    /// Shows who controls this PC for as long as there is someone.
    pub fn controlled(&mut self, text: &str) -> Result<(), PlatformError> {
        if text.is_empty() {
            if let Some(strip) = self.strip.take() {
                strip.close()?;
            }
            return Ok(());
        }
        if let Some(strip) = &self.strip {
            strip.say(text);
        } else {
            self.strip = Some(Shown::open(text)?);
        }
        Ok(())
    }

    /// Draws the strip where that isn't Slint's own work.
    pub fn draw(&self) {
        if let Some(strip) = &self.strip {
            strip.draw();
        }
    }

    #[cfg(target_os = "linux")]
    pub fn strip_event(&mut self, event: farhand_linux::BannerEvent) {
        if let Some(strip) = &mut self.strip {
            strip.event(event);
        }
    }

    pub fn ask(
        &mut self,
        id: ApprovalId,
        name: String,
        seconds: u32,
        theme: i32,
    ) -> Result<(), PlatformError> {
        let until = Instant::now() + Duration::from_secs(seconds.into());
        self.questions.push(Question {
            id,
            name,
            until,
            seconds,
        });
        if self.window.is_none() {
            let window = with_role(Role::Approval, Approval::new)?;
            window.invoke_theme(theme);
            window.on_answer(|yes| post(move |app| app.answer(yes)));
            // Closing it is a no.
            window.window().on_close_requested(|| {
                post(|app| app.answer(false));
                CloseRequestResponse::KeepWindowShown
            });
            window.show()?;
            let weak = window.as_weak();
            slint::Timer::single_shot(Duration::from_millis(150), move || {
                if let Some(window) = weak.upgrade() {
                    window.window().with_winit_window(|window| {
                        window.focus_window();
                        window.request_user_attention(Some(
                            winit::window::UserAttentionType::Critical,
                        ));
                    });
                }
            });
            self.window = Some(window);
        }
        self.tick(Instant::now());
        Ok(())
    }

    /// Whether a question still waits. One whose time is over gets no answer
    /// from here: the core has said no by itself.
    pub fn tick(&mut self, now: Instant) -> bool {
        self.questions.retain(|question| question.until > now);
        let Some(first) = self.questions.first() else {
            if let Some(window) = self.window.take() {
                // A window that can't be hidden has gone already.
                let _ = window.hide();
            }
            return false;
        };
        if let Some(window) = &self.window {
            let left = first.until.saturating_duration_since(now).as_secs_f32();
            window.set_name(first.name.as_str().into());
            window.set_left(left.ceil() as i32);
            window.set_of(first.seconds as i32);
            window.set_waiting(self.questions.len() as i32 - 1);
        }
        true
    }

    /// The question that is on the screen, now answered.
    fn take(&mut self) -> Option<ApprovalId> {
        (!self.questions.is_empty()).then(|| self.questions.remove(0).id)
    }

    pub fn answered(&mut self, id: ApprovalId) {
        self.questions.retain(|question| question.id != id);
        self.tick(Instant::now());
    }
}

impl App {
    fn answer(&mut self, yes: bool) {
        let Some(id) = self.hosting.take() else {
            return;
        };
        if let Ok(net) = &self.net {
            net.answer(id, yes);
        }
        self.hosting.tick(Instant::now());
    }
}
