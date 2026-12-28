use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::util::lock;

/// What a media thread is asked to do: nothing, or the newest `T`. The thread
/// sleeps in here, and wakes as soon as anything changes.
pub(crate) struct Wanted<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

struct State<T> {
    value: Option<T>,
    /// Counts the changes to `value`.
    version: u64,
    /// Counts everything worth waking up for.
    pokes: u64,
    closed: bool,
}

impl<T: Clone> Wanted<T> {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State {
                value: None,
                version: 0,
                pokes: 0,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn set(&self, value: Option<T>) {
        self.change(|state| {
            state.value = value;
            state.version += 1;
        });
    }

    /// Takes the wish back, unless a newer one came in meanwhile.
    pub(crate) fn clear(&self, version: u64) {
        self.change(|state| {
            if state.version == version {
                state.value = None;
                state.version += 1;
            }
        });
    }

    /// The thread is to end.
    pub(crate) fn close(&self) {
        self.change(|state| {
            state.closed = true;
            state.version += 1;
        });
    }

    /// Something the thread looks at elsewhere has changed.
    pub(crate) fn poke(&self) {
        self.change(|_| {});
    }

    /// Waits until something is wanted. `None` says that the thread is to
    /// end.
    pub(crate) fn next(&self) -> Option<(T, u64)> {
        let state = self
            .changed
            .wait_while(lock(&self.state), |state| {
                !state.closed && state.value.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return None;
        }
        state.value.clone().map(|value| (value, state.version))
    }

    /// Nothing is wanted, and the thread isn't to end.
    pub(crate) fn is_idle(&self) -> bool {
        let state = lock(&self.state);
        !state.closed && state.value.is_none()
    }

    pub(crate) fn is_current(&self, version: u64) -> bool {
        lock(&self.state).version == version
    }

    /// Reads the counter that [`Self::wait`] compares with. Read it before
    /// looking at what a poke is about, so that none is missed.
    pub(crate) fn pokes(&self) -> u64 {
        lock(&self.state).pokes
    }

    /// Waits for a change after `pokes` was read, for at most `time`.
    pub(crate) fn wait(&self, pokes: u64, time: Duration) {
        drop(
            self.changed
                .wait_timeout_while(lock(&self.state), time, |state| state.pokes == pokes),
        );
    }

    fn change(&self, change: impl FnOnce(&mut State<T>)) {
        let mut state = lock(&self.state);
        change(&mut state);
        state.pokes += 1;
        drop(state);
        self.changed.notify_all();
    }
}
