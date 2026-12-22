use std::fmt::Debug;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::util::lock;

/// Far more than anything here takes, for a machine that is busy.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);

/// Everything that happened, for a test that waits for something.
pub(super) struct Log<T> {
    entries: Mutex<Vec<T>>,
    added: Condvar,
}

impl<T: Debug + Clone> Log<T> {
    pub(super) fn new() -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
            added: Condvar::new(),
        }
    }

    pub(super) fn push(&self, entry: T) {
        lock(&self.entries).push(entry);
        self.added.notify_all();
    }

    pub(super) fn all(&self) -> Vec<T> {
        lock(&self.entries).clone()
    }

    pub(super) fn clear(&self) {
        lock(&self.entries).clear();
    }

    pub(super) fn has(&self, find: impl Fn(&T) -> bool) -> bool {
        lock(&self.entries).iter().any(find)
    }

    /// Waits until `find` gives something for all entries so far.
    #[track_caller]
    pub(super) fn until<R>(&self, mut find: impl FnMut(&[T]) -> Option<R>) -> R {
        let mut found = None;
        let (entries, _) = self
            .added
            .wait_timeout_while(lock(&self.entries), PATIENCE, |entries| {
                found = find(entries);
                found.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        let Some(found) = found else {
            let last: Vec<String> = entries
                .iter()
                .rev()
                .take(30)
                .map(|entry| format!("{entry:.300?}"))
                .collect();
            panic!("it never happened. The last first:\n{}", last.join("\n"));
        };
        found
    }

    /// Waits for one entry that `find` likes.
    #[track_caller]
    pub(super) fn wait<R>(&self, mut find: impl FnMut(&T) -> Option<R>) -> R {
        self.until(|entries| entries.iter().find_map(&mut find))
    }
}

/// Waits for something that no log tells of.
#[track_caller]
pub(super) fn eventually(mut is_so: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !is_so() {
        assert!(start.elapsed() < PATIENCE, "it never became so");
        std::thread::sleep(Duration::from_millis(5));
    }
}
