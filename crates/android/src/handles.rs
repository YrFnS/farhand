//! Kotlin holds numbers, never pointers. A number that is closed or made up
//! finds nothing here.

use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::jvm;

/// Counts up across every registry, so that a viewer's number is never a
/// node's, and none is used twice.
static NEXT: AtomicI64 = AtomicI64::new(1);

pub struct Registry<T> {
    entries: Mutex<BTreeMap<i64, Arc<T>>>,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Registry<T> {
    pub const fn new() -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<i64, Arc<T>>> {
        // Nothing here can stop halfway, so a poisoned map is a whole one.
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn open(&self, value: T) -> i64 {
        let handle = NEXT.fetch_add(1, Ordering::Relaxed);
        self.lock().insert(handle, Arc::new(value));
        handle
    }

    /// Whoever gets it keeps it alive through a `close` on another thread.
    pub fn get(&self, handle: i64) -> Option<Arc<T>> {
        self.lock().get(&handle).cloned()
    }

    /// Closing twice does nothing. A number that was never given out is
    /// refused.
    pub fn close(&self, handle: i64) -> bool {
        // The value goes away after the lock: its own ending may come back
        // here.
        let closed = self.lock().remove(&handle);
        closed.is_some() || (1..NEXT.load(Ordering::Relaxed)).contains(&handle)
    }
}

/// Ends its value on a thread of its own when that happens inside a callback.
/// A node waits for its threads as it ends, and Kotlin may close it from one
/// of them.
pub struct Owned<T: Send + 'static>(Option<T>);

impl<T: Send + 'static> Owned<T> {
    pub fn new(value: T) -> Self {
        Self(Some(value))
    }
}

impl<T: Send + 'static> Deref for Owned<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0.as_ref().expect("only `drop` takes the value out")
    }
}

impl<T: Send + 'static> Drop for Owned<T> {
    fn drop(&mut self) {
        let value = self.0.take();
        if jvm::inside_kotlin() {
            // Without a thread to spare, the value ends right here.
            let _ = std::thread::Builder::new()
                .name("farhand-close".into())
                .spawn(move || drop(value));
        }
    }
}

#[cfg(test)]
#[path = "handles_tests.rs"]
mod tests;
