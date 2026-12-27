//! Made-up screens that can be dark.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use farhand_platform::{Darkness, Error, OnLight, Result};

use super::fake::Done;
use super::log::Log;
use crate::util::lock;

#[derive(Default)]
pub(super) struct FakeDark {
    pub can: AtomicBool,
    /// Another program has the screens.
    pub busy: AtomicBool,
    on_light: Mutex<Option<OnLight>>,
}

impl FakeDark {
    pub(super) fn darken(
        &self,
        log: &Arc<Log<Done>>,
        on_light: OnLight,
    ) -> Result<Box<dyn Darkness>> {
        if self.busy.load(Ordering::Relaxed) {
            return Err(Error::Failed("Something else has the screens.".into()));
        }
        log.push(Done::Darkened);
        *lock(&self.on_light) = Some(on_light);
        Ok(Box::new(Dark {
            log: Arc::clone(log),
            locks: true,
        }))
    }

    /// They light up by themselves.
    pub(super) fn end(&self, why: &str) {
        let on_light = lock(&self.on_light).take().unwrap();
        on_light(Error::Lost(why.into()));
    }
}

struct Dark {
    log: Arc<Log<Done>>,
    locks: bool,
}

impl Darkness for Dark {
    fn light(mut self: Box<Self>) {
        self.locks = false;
    }
}

impl Drop for Dark {
    fn drop(&mut self) {
        self.log.push(Done::Lit { locked: self.locks });
    }
}
