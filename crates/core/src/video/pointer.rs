//! Leaves the pointer out of the pictures for a viewer that draws it itself,
//! and tells that viewer what it looks like. While somebody else moves it,
//! as with this device's own mouse, it is in the pictures after all.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use farhand_platform::{HostBackend, PointerShape, VideoSource};
use farhand_proto::InputEvent;

use crate::util::lock;

/// How often to look where the pointer is.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// A desktop acts on a movement in its own time. What moves this soon after
/// the viewer's hand was moved by it.
const SETTLED: Duration = Duration::from_millis(300);

/// When the viewer last moved the pointer.
#[derive(Default)]
pub(crate) struct Hand(Mutex<Option<Instant>>);

impl Hand {
    /// Hears of each event before it is done.
    pub(crate) fn does(&self, event: &InputEvent) {
        match event {
            InputEvent::PointerTo { .. }
            | InputEvent::PointerBy { .. }
            | InputEvent::Touch { .. } => *lock(&self.0) = Some(Instant::now()),
            InputEvent::Button { .. }
            | InputEvent::Scroll { .. }
            | InputEvent::Key { .. }
            | InputEvent::Text(_)
            | InputEvent::System(_)
            | InputEvent::ReleaseAll => {}
        }
    }
}

/// For one source, which starts with the pointer in its pictures.
#[derive(Default)]
pub(super) struct Pointer {
    apart: bool,
    told: Option<PointerShape>,
    /// Somebody else moved it since the viewer's hand did.
    others: bool,
    /// Where it was, and when that was seen.
    seen: Option<((i32, i32), Instant)>,
}

impl Pointer {
    /// Does as the viewer asks now. Gives what it has to hear.
    pub(super) fn follow(
        &mut self,
        apart: bool,
        hand: &Hand,
        source: &mut dyn VideoSource,
        backend: &dyn HostBackend,
    ) -> Option<PointerShape> {
        if apart != self.apart {
            source.set_pointer(!apart);
            *self = Self {
                apart,
                ..Self::default()
            };
        }
        if !apart {
            return None;
        }
        let others = self.others_move(hand, backend);
        if others != self.others {
            self.others = others;
            source.set_pointer(others);
        }
        let shape = backend.pointer_shape()?;
        (self.told.as_ref() != Some(&shape)).then(|| {
            self.told = Some(shape.clone());
            shape
        })
    }

    fn others_move(&mut self, hand: &Hand, backend: &dyn HostBackend) -> bool {
        let moved = *lock(&hand.0);
        if moved.is_some_and(|moved| moved.elapsed() < SETTLED) {
            self.seen = None;
            return false;
        }
        if let Some((_, when)) = self.seen
            && when.elapsed() < LOOK_EVERY
        {
            return self.others;
        }
        let Some(at) = backend.pointer_at() else {
            return self.others;
        };
        let before = self.seen.replace((at, Instant::now()));
        self.others || before.is_some_and(|(before, _)| before != at)
    }
}
