use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::exchange::By;
use crate::Result;
use crate::util::{lock, random};

const WRONG_TRIES: u8 = 3;
/// Also counts those that were given up halfway and prove nothing.
const TRIES: u8 = 20;

/// The offer that is open on this device, if one is.
#[derive(Default)]
pub(crate) struct Offers {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    open: Option<Offer>,
    count: u64,
}

struct Offer {
    number: u64,
    passwords: Passwords,
    until: Instant,
    wrong: u8,
    tries: u8,
    /// One device at a time.
    busy: bool,
}

#[derive(Clone)]
pub(crate) struct Passwords {
    pub secret: [u8; 16],
    pub code: String,
}

impl Passwords {
    fn new() -> Result<Self> {
        let digits = u64::from_le_bytes(random()?) % 100_000_000;
        Ok(Self {
            secret: random()?,
            code: format!("{digits:08}"),
        })
    }

    pub(crate) fn get(&self, by: By) -> Vec<u8> {
        match by {
            By::Link => self.secret.to_vec(),
            By::Code => self.code.as_bytes().to_vec(),
        }
    }
}

impl Offers {
    /// Returns the offer's number, to close it by when its time is up.
    pub(crate) fn open(&self, time: Duration) -> Result<(u64, Passwords)> {
        let passwords = Passwords::new()?;
        let mut state = lock(&self.state);
        state.count += 1;
        let number = state.count;
        state.open = Some(Offer {
            number,
            passwords: passwords.clone(),
            until: Instant::now() + time,
            wrong: 0,
            tries: 0,
            busy: false,
        });
        Ok((number, passwords))
    }

    /// Returns whether one was open.
    pub(crate) fn close(&self) -> bool {
        lock(&self.state).open.take().is_some()
    }

    /// Closes this one offer. Returns whether it was still open.
    pub(crate) fn close_number(&self, number: u64) -> bool {
        lock(&self.state)
            .open
            .take_if(|offer| offer.number == number)
            .is_some()
    }

    /// A device wants to pair.
    pub(crate) fn begin(&self) -> Begin<'_> {
        let mut state = lock(&self.state);
        let Some(offer) = state
            .open
            .as_mut()
            .filter(|offer| Instant::now() < offer.until && offer.tries < TRIES)
        else {
            return Begin::Closed;
        };
        if offer.busy {
            return Begin::Busy;
        }
        offer.busy = true;
        offer.tries += 1;
        Begin::Try(Try {
            offers: self,
            number: offer.number,
            passwords: offer.passwords.clone(),
        })
    }

    fn with<T>(&self, number: u64, change: impl FnOnce(&mut Offer) -> T) -> Option<T> {
        lock(&self.state)
            .open
            .as_mut()
            .filter(|offer| offer.number == number)
            .map(change)
    }
}

pub(crate) enum Begin<'a> {
    Closed,
    Busy,
    Try(Try<'a>),
}

/// One device's go at the offer. Dropping it lets the next one in.
pub(crate) struct Try<'a> {
    offers: &'a Offers,
    number: u64,
    pub passwords: Passwords,
}

impl Try<'_> {
    /// The device proved itself, and that uses the offer up. Returns whether
    /// it was still open.
    pub(crate) fn accept(&self) -> bool {
        let in_time = self
            .offers
            .with(self.number, |offer| Instant::now() < offer.until);
        in_time == Some(true) && self.offers.close_number(self.number)
    }

    /// Returns whether this was one wrong try too many, which closes the
    /// offer.
    pub(crate) fn wrong(&self) -> bool {
        let wrong = self.offers.with(self.number, |offer| {
            offer.wrong += 1;
            offer.wrong
        });
        wrong.is_some_and(|wrong| wrong >= WRONG_TRIES) && self.offers.close_number(self.number)
    }
}

impl Drop for Try<'_> {
    fn drop(&mut self) {
        self.offers.with(self.number, |offer| offer.busy = false);
    }
}

#[cfg(test)]
#[path = "offer_tests.rs"]
mod tests;
