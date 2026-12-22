//! Buffers that come back when whoever borrowed them lets go.

use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// Spares that wait. More than the pictures under way at once are never
/// needed for long, and each may be 30 MB.
const SPARES: usize = 4;

type Shelf<T> = Mutex<Vec<T>>;

/// Everything in one pool is alike: a new size starts a new pool, and what
/// was borrowed from the old one is freed instead of returned.
#[derive(Debug)]
pub struct Pool<T> {
    spare: Arc<Shelf<T>>,
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self {
            spare: Arc::default(),
        }
    }
}

impl<T> Pool<T> {
    /// A spare, or a new one when all are out.
    pub fn take<E>(&self, make: impl FnOnce() -> Result<T, E>) -> Result<Lent<T>, E> {
        let spare = shelf(&self.spare).pop();
        Ok(Lent {
            item: Some(match spare {
                Some(item) => item,
                None => make()?,
            }),
            home: Arc::downgrade(&self.spare),
        })
    }
}

fn shelf<T>(shelf: &Shelf<T>) -> std::sync::MutexGuard<'_, Vec<T>> {
    // A list of spares can't be left half changed.
    shelf.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
pub struct Lent<T> {
    /// Taken only by `drop`.
    item: Option<T>,
    home: Weak<Shelf<T>>,
}

impl<T> Deref for Lent<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.item.as_ref().expect("only drop takes the item")
    }
}

impl<T> std::ops::DerefMut for Lent<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.item.as_mut().expect("only drop takes the item")
    }
}

impl AsRef<[u8]> for Lent<Vec<u8>> {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl<T> Drop for Lent<T> {
    fn drop(&mut self) {
        let Some(home) = self.home.upgrade() else {
            return;
        };
        let mut spares = shelf(&home);
        if spares.len() < SPARES {
            spares.extend(self.item.take());
        }
    }
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod tests;
