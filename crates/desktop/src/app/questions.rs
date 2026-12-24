//! Which device waits for a yes, and which of them an answer is for.

use std::time::{Duration, Instant};

use farhand_core::ApprovalId;

/// After one question took another's place, for this long a click was still
/// meant for the one before.
const NOTICED: Duration = Duration::from_millis(800);

pub struct Question {
    id: ApprovalId,
    pub name: String,
    pub until: Instant,
    pub seconds: u32,
}

/// The first one is on the screen.
#[derive(Default)]
pub struct Questions {
    list: Vec<Question>,
    /// What the person sees, and since when if it took another's place.
    shown: Option<(ApprovalId, Option<Instant>)>,
}

impl Questions {
    pub fn ask(&mut self, id: ApprovalId, name: String, seconds: u32, now: Instant) {
        self.list.push(Question {
            id,
            name,
            until: now + Duration::from_secs(seconds.into()),
            seconds,
        });
    }

    /// The one to show from now on. One whose time is over is gone: the core
    /// has said no by itself.
    pub fn first(&mut self, now: Instant) -> Option<&Question> {
        self.list.retain(|question| question.until > now);
        let first = self.list.first();
        self.shown = first.map(|first| match self.shown {
            Some((id, since)) if id == first.id => (id, since),
            before => (first.id, before.map(|_| now)),
        });
        first
    }

    pub fn waiting(&self) -> usize {
        self.list.len()
    }

    /// The person pressed a button. Gives the question that it answers: the
    /// one they saw, if it still waits and they had time to see it.
    pub fn answer(&mut self, yes: bool, now: Instant) -> Option<ApprovalId> {
        let (id, since) = self.shown?;
        let new = since.is_some_and(|since| now.saturating_duration_since(since) < NOTICED);
        if yes && new {
            return None;
        }
        let at = self.list.iter().position(|question| question.id == id)?;
        Some(self.list.remove(at).id)
    }

    /// It was answered elsewhere, or the device gave up.
    pub fn over(&mut self, id: ApprovalId) {
        self.list.retain(|question| question.id != id);
    }
}

#[cfg(test)]
#[path = "questions_tests.rs"]
mod tests;
