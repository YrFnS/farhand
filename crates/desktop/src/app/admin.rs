//! The setting that farhand runs as administrator.

use std::thread;

use super::App;
use crate::lang::tr;
use crate::prefs::Prefs;
use crate::sys::admin::{self, Standing};

impl App {
    /// Whoever controls this PC can't turn it on for themselves.
    pub(super) fn may_become_administrator(&self, new: &Prefs) -> Result<(), String> {
        if !new.as_administrator || self.prefs.as_administrator {
            return Ok(());
        }
        self.net()?.may_give().map_err(|error| error.to_string())?;
        if admin::standing() == Standing::Neither {
            return Err(tr!(
                "Windows can't give farhand more rights in this account."
            ));
        }
        Ok(())
    }

    /// `was` is what the setting said before.
    pub(super) fn administrator_set(&mut self, was: bool) {
        match (was, self.prefs.as_administrator) {
            (false, true) => self.become_administrator(false),
            (true, false) if admin::standing() == Standing::Is => self.say(
                tr!("farhand runs as administrator until you quit it and start it again."),
                false,
            ),
            _ => {}
        }
    }

    /// Where the setting says so and Windows lets it.
    pub(super) fn become_administrator(&self, background: bool) {
        if !self.prefs.as_administrator || admin::standing() != Standing::CanBe {
            return;
        }
        // Windows' question may stay open for minutes. This farhand can be
        // reached until the other one takes its place.
        thread::spawn(move || {
            if let Err(why) = admin::become_one(background) {
                super::say(
                    tr!(
                        "farhand goes on without an administrator's rights: {why}.",
                        why = why
                    ),
                    true,
                );
            }
        });
    }
}
