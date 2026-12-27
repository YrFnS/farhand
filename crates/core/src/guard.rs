//! Someone who controls this device can press farhand's own buttons on it.
//! They must not get themselves, or a friend, more than they were given: so
//! while a device has its hands on this one, trust can be taken away here and
//! not given. Whoever is here stops the session first, which one press does.
//!
//! This holds for farhand's own doors. What else a hand on the mouse can do
//! to a PC, such as opening a terminal, is the meaning of that right.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use farhand_proto::Rights;

use crate::session::{Session, Sessions};
use crate::util::lock;
use crate::{Error, Result, Role};

/// The last press may still be on its way through the system when the one
/// who made it has gone.
const LAST_PRESS: Duration = if cfg!(test) {
    Duration::from_millis(500)
} else {
    Duration::from_secs(3)
};

#[derive(Default)]
pub(crate) struct Guard {
    hands_gone: Mutex<Option<Instant>>,
}

impl Guard {
    /// Call it before a session ends or loses the right to control.
    pub(crate) fn hands_go(&self, session: &Session) {
        if has_hands(session) {
            *lock(&self.hands_gone) = Some(Instant::now());
        }
    }

    /// Whether what is pressed here may have been pressed from elsewhere.
    pub(crate) fn hands(&self, sessions: &Sessions) -> bool {
        // In this order, or a session that ends in between is missed.
        sessions.all().iter().any(|session| has_hands(session))
            || lock(&self.hands_gone).is_some_and(|at| at.elapsed() < LAST_PRESS)
    }

    /// For everything that gives a device more than it had.
    pub(crate) fn may_give(&self, sessions: &Sessions) -> Result<()> {
        if self.hands(sessions) {
            Err(Error::Controlled)
        } else {
            Ok(())
        }
    }
}

fn has_hands(session: &Session) -> bool {
    session.role == Role::Host && session.was_open() && session.rights.borrow().control
}

/// Whether someone elsewhere sees this screen, and a pairing code on it.
pub(crate) fn eyes(sessions: &Sessions) -> bool {
    sessions.all().iter().any(|session| {
        let rights = *session.rights.borrow();
        session.role == Role::Host && session.was_open() && (rights.view || rights.control)
    })
}

/// Whether `new` has anything that `old` lacks.
pub(crate) fn gives(old: Rights, new: Rights) -> bool {
    (new.view && !old.view)
        || (new.control && !old.control)
        || (new.clipboard && !old.clipboard)
        || (new.files && !old.files)
        || (new.unattended && !old.unattended)
        || (new.browse && !old.browse)
}
