//! Follows one tap from its arrival to the first encoded frame that shows it.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

/// A frame this small never counts as the changed picture.
const FLOOR: usize = 6_000;
/// The changed picture is this many times bigger than a usual recent frame.
const JUMP: usize = 3;
const RECENT: usize = 30;

#[derive(Default)]
pub struct Taps(Mutex<State>);

#[derive(Default)]
struct State {
    waiting: Option<Waiting>,
    recent: VecDeque<usize>,
}

struct Waiting {
    id: u32,
    arrived: Instant,
    clicked: Option<Instant>,
    drawn: Option<Instant>,
}

/// Where the PC's share of one tap went, in microseconds since it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: u32,
    /// The click had reached the window through the system.
    pub clicked: u32,
    /// The window had handed over the new picture.
    pub drawn: u32,
    /// The first encoded frame with the new picture was ready to send.
    pub encoded: u32,
}

impl Taps {
    pub fn arrived(&self, id: u32, now: Instant) {
        self.0.lock().unwrap().waiting = Some(Waiting {
            id,
            arrived: now,
            clicked: None,
            drawn: None,
        });
    }

    pub fn clicked(&self, now: Instant) {
        if let Some(w) = &mut self.0.lock().unwrap().waiting {
            w.clicked.get_or_insert(now);
        }
    }

    pub fn drawn(&self, now: Instant) {
        if let Some(w) = &mut self.0.lock().unwrap().waiting
            && w.clicked.is_some()
        {
            w.drawn.get_or_insert(now);
        }
    }

    /// Judges one encoded frame. The pattern stands still between taps, so
    /// the frame that changes it is far bigger than the ones around it.
    pub fn frame(&self, size: usize, now: Instant) -> Option<Shown> {
        let mut state = self.0.lock().unwrap();
        let mut sorted: Vec<usize> = state.recent.iter().copied().collect();
        sorted.sort_unstable();
        let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
        state.recent.push_back(size);
        if state.recent.len() > RECENT {
            state.recent.pop_front();
        }
        if size < FLOOR.max(usual * JUMP) {
            return None;
        }
        let w = state.waiting.take_if(|w| w.drawn.is_some())?;
        let since = |t: Instant| t.duration_since(w.arrived).as_micros() as u32;
        Some(Shown {
            id: w.id,
            clicked: since(w.clicked?),
            drawn: since(w.drawn?),
            encoded: since(now),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_first_big_frame_after_the_redraw_is_the_tap() {
        let taps = Taps::default();
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        for i in 0..40 {
            assert_eq!(taps.frame(200, at(i)), None);
        }
        taps.arrived(7, at(100));
        assert_eq!(
            taps.frame(50_000, at(101)),
            None,
            "big, but nothing was redrawn yet"
        );
        taps.clicked(at(103));
        taps.drawn(at(105));
        assert_eq!(
            taps.frame(300, at(110)),
            None,
            "a small frame still shows the old picture"
        );
        let shown = taps.frame(50_000, at(120)).unwrap();
        assert_eq!(
            shown,
            Shown {
                id: 7,
                clicked: 3_000,
                drawn: 5_000,
                encoded: 20_000
            }
        );
        assert_eq!(taps.frame(50_000, at(130)), None, "one tap counts once");
    }

    #[test]
    fn a_redraw_without_a_click_is_not_counted() {
        let taps = Taps::default();
        let now = Instant::now();
        taps.arrived(1, now);
        taps.drawn(now);
        assert_eq!(taps.frame(90_000, now), None);
    }
}
