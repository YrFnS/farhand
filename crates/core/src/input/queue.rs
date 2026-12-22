use std::collections::VecDeque;

use farhand_proto::{InputEvent, TouchPhase};

/// Input that waits to be sent, or to be done. Movements that pile up are
/// joined, so a slow moment makes the pointer jump and never lag behind.
/// Everything else keeps its place and is never dropped.
#[derive(Debug, Default)]
pub(crate) struct InputQueue {
    events: VecDeque<InputEvent>,
}

/// Only a dead connection or a stuck system gets this far behind.
pub(crate) const MAX_WAITING: usize = 4096;

impl InputQueue {
    /// Returns whether it fit.
    #[must_use]
    pub(crate) fn push(&mut self, event: InputEvent) -> bool {
        if self.join(&event) {
            return true;
        }
        if self.events.len() >= MAX_WAITING {
            return false;
        }
        self.events.push_back(event);
        true
    }

    pub(crate) fn pop(&mut self) -> Option<InputEvent> {
        self.events.pop_front()
    }

    pub(crate) fn len(&self) -> usize {
        self.events.len()
    }

    pub(crate) fn clear(&mut self) {
        self.events.clear();
    }

    /// Puts the event into one that waits, where that changes nothing but
    /// the number of steps.
    fn join(&mut self, event: &InputEvent) -> bool {
        match event {
            InputEvent::Touch {
                id,
                phase: TouchPhase::Move,
                ..
            } => self.join_touch(*id, event),
            InputEvent::PointerTo { .. }
            | InputEvent::PointerBy { .. }
            | InputEvent::Scroll { .. } => self
                .events
                .back_mut()
                .is_some_and(|last| join_pointer(last, event)),
            InputEvent::Touch { .. }
            | InputEvent::Button { .. }
            | InputEvent::Key { .. }
            | InputEvent::Text(_)
            | InputEvent::System(_)
            | InputEvent::ReleaseAll => false,
        }
    }

    /// Fingers move at the same time, so the newest events may be moves of
    /// several. This one can join its own finger's, as long as nothing but
    /// moves of fingers lies in between.
    fn join_touch(&mut self, finger: u8, event: &InputEvent) -> bool {
        for waiting in self.events.iter_mut().rev() {
            let InputEvent::Touch {
                id,
                phase: TouchPhase::Move,
                ..
            } = waiting
            else {
                return false;
            };
            if *id == finger {
                *waiting = event.clone();
                return true;
            }
        }
        false
    }
}

fn join_pointer(last: &mut InputEvent, event: &InputEvent) -> bool {
    if let (InputEvent::PointerTo { screen: a, .. }, InputEvent::PointerTo { screen: b, .. }) =
        (&*last, event)
        && a == b
    {
        *last = event.clone();
        return true;
    }
    if let (
        InputEvent::PointerBy { dx, dy } | InputEvent::Scroll { dx, dy },
        InputEvent::PointerBy { dx: x, dy: y } | InputEvent::Scroll { dx: x, dy: y },
    ) = (&mut *last, event)
    {
        let sum = (*dx + x, *dy + y);
        if std::mem::discriminant(last) == std::mem::discriminant(event) {
            set_step(last, sum);
            return true;
        }
    }
    false
}

fn set_step(event: &mut InputEvent, step: (f32, f32)) {
    if let InputEvent::PointerBy { dx, dy } | InputEvent::Scroll { dx, dy } = event {
        (*dx, *dy) = step;
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
