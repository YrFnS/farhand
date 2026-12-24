//! Which of the changes Windows reports are worth a new picture.

use std::time::{Duration, Instant};

/// Just after the start Windows may hand out a picture it hasn't drawn yet.
/// If no better one follows in this time, that was a real one.
const DOUBT: Duration = Duration::from_millis(250);

/// One report, in the words of `DXGI_OUTDUPL_FRAME_INFO`. Times are ticks of
/// Windows' counter, and 0 says that nothing of the kind happened.
#[derive(Debug, Clone, Copy, Default)]
pub struct Report {
    /// `LastPresentTime`: when the screen was drawn.
    pub drawn: i64,
    /// `LastMouseUpdateTime`: when the pointer moved or changed.
    pub pointed: i64,
    /// The pointer's corner, if it is on this screen and shows. It means
    /// something only with `pointed`.
    pub corner: Option<(i32, i32)>,
    pub new_shape: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whole {
    Missing,
    /// There is a picture, but Windows didn't say that it drew it.
    Doubtful(Instant),
    Sure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Ticks(i64),
    Now,
}

#[derive(Debug)]
pub struct Changes {
    /// What there is of the screen since `restart`.
    whole: Whole,
    /// Whether the pointer is part of the picture.
    with_pointer: bool,
    corner: Option<(i32, i32)>,
    /// The pointer went into the picture or out of it.
    switched: bool,
}

impl Changes {
    pub fn new() -> Self {
        Self {
            whole: Whole::Missing,
            with_pointer: true,
            corner: None,
            switched: false,
        }
    }

    pub fn set_pointer(&mut self, shown: bool) {
        self.switched |= self.with_pointer != shown;
        self.with_pointer = shown;
    }

    /// Whether the picture has to be drawn anew though no report came.
    pub fn redraw(&self) -> bool {
        self.whole == Whole::Sure && self.switched
    }

    pub fn drawn(&mut self) {
        self.switched = false;
    }

    /// The next report is about a new copy of the screen, so whatever it
    /// says, that copy has to be taken.
    pub fn restart(&mut self) {
        self.whole = Whole::Missing;
    }

    /// Where to draw the pointer.
    pub fn pointer(&self) -> Option<(i32, i32)> {
        self.corner.filter(|_| self.with_pointer)
    }

    /// Whether the screen handed out with this report is new.
    pub fn is_new(&self, report: &Report) -> bool {
        report.drawn != 0 || self.whole == Whole::Missing
    }

    /// When the change happened, if it shows.
    pub fn note(&mut self, report: &Report, now: Instant) -> Option<When> {
        let mut pointer = report.new_shape && self.corner.is_some();
        if report.pointed != 0 {
            pointer |= report.corner.is_some() || self.corner.is_some();
            self.corner = report.corner;
        }
        if report.drawn != 0 {
            self.whole = Whole::Sure;
            return Some(When::Ticks(report.drawn));
        }
        match self.whole {
            Whole::Missing => {
                self.whole = Whole::Doubtful(now);
                None
            }
            Whole::Doubtful(_) => None,
            Whole::Sure if pointer && self.with_pointer => Some(match report.pointed {
                0 => When::Now,
                ticks => When::Ticks(ticks),
            }),
            Whole::Sure => None,
        }
    }

    /// How long to wait for the next report, when there are `left` in all.
    pub fn wait(&self, left: Duration, now: Instant) -> Duration {
        match self.whole {
            Whole::Doubtful(since) => {
                left.min(DOUBT.saturating_sub(now.saturating_duration_since(since)))
            }
            Whole::Missing | Whole::Sure => left,
        }
    }

    /// No report came. Whether the picture that was in doubt will do.
    pub fn settle(&mut self, now: Instant) -> bool {
        let done = matches!(self.whole, Whole::Doubtful(since)
            if now.saturating_duration_since(since) >= DOUBT);
        if done {
            self.whole = Whole::Sure;
        }
        done
    }
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod tests;
