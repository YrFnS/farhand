//! Keys whose release Windows kept from arriving, because a window that runs
//! as administrator or the lock screen was in front. Windows goes on taking
//! them for pressed, so a later click would be a Ctrl+click. They are let go
//! of as soon as something is in front that farhand may control.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use farhand_proto::Key;

use super::blocked::Blocked;
use super::post;
use crate::keys::stroke;

/// Time between two looks, short at first and longer once someone has left
/// the PC at such a window.
const SOON: Duration = Duration::from_millis(100);
const SELDOM: Duration = Duration::from_secs(1);

/// One for the whole program: the session that pressed them may be over, and
/// the next one may press them again.
static OWED: Mutex<Owed> = Mutex::new(Owed {
    keys: BTreeSet::new(),
    looked_after: false,
});

struct Owed {
    keys: BTreeSet<Key>,
    /// A thread waits for the moment to let go of them.
    looked_after: bool,
}

fn owed() -> MutexGuard<'static, Owed> {
    OWED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The release of this key didn't arrive.
pub fn add(key: Key) {
    let mut owed = owed();
    owed.keys.insert(key);
    if !owed.looked_after {
        // Without a thread the next event does it.
        owed.looked_after = thread::Builder::new()
            .name("farhand-keys-owed".into())
            .spawn(look_after)
            .is_ok();
    }
}

/// It is held on purpose again.
pub fn pressed(key: Key) {
    owed().keys.remove(&key);
}

/// Lets go of what is owed, if that arrives now. Before each event, so that
/// it comes with no key that nobody holds.
pub fn settle(blocked: &mut Blocked) {
    owed().settle(|| blocked.check().is_ok(), let_go);
}

fn let_go(key: Key) -> bool {
    stroke(key).is_none_or(|stroke| post::post(&[post::key(stroke, false)]).is_ok())
}

fn look_after() {
    let mut blocked = Blocked::new();
    let mut pause = SOON;
    loop {
        thread::sleep(pause);
        let mut owed = owed();
        owed.settle(|| blocked.check().is_ok(), let_go);
        if owed.keys.is_empty() {
            owed.looked_after = false;
            return;
        }
        drop(owed);
        pause = pause.mul_f32(1.1).min(SELDOM);
    }
}

impl Owed {
    /// `arrives` says whether what is sent now gets through. Asked before
    /// and after each: the window in front may change in between.
    fn settle(&mut self, mut arrives: impl FnMut() -> bool, mut up: impl FnMut(Key) -> bool) {
        self.keys
            .retain(|key| !(arrives() && up(*key) && arrives()));
    }
}

#[cfg(test)]
#[path = "owed_tests.rs"]
mod tests;
