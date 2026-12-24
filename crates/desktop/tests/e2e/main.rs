//! The real farhand on two private Sway desktops, used as its owner would.
//!
//! `scripts/e2e.sh` runs it. An ordinary `cargo test` skips it, because it
//! takes minutes and a quiet computer. It is skipped too, with a word, where
//! Sway isn't installed.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, reason = "tests")]

mod endings;
mod eyes;
mod input;
mod notes;
mod own_screen;
mod pc;
mod phone;
mod picture;
mod pointer;
mod screens;
mod sharing;
mod sound;
mod speed;
mod windows;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// One test at a time: each runs two desktops, and some look at the clock.
fn turn() -> Option<MutexGuard<'static, ()>> {
    static ONE: Mutex<()> = Mutex::new(());
    if std::env::var_os("FARHAND_E2E").is_none() {
        eprintln!("SKIPPED: scripts/e2e.sh runs it");
        return None;
    }
    for program in ["sway", "swaymsg", "dbus-daemon"] {
        if !farhand_linux::testing::has(program) {
            eprintln!("SKIPPED: {program} isn't installed");
            return None;
        }
    }
    Some(ONE.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Ends a test early where [`turn`] says so.
macro_rules! alone {
    () => {
        let Some(_alone) = crate::turn() else {
            return;
        };
    };
}
use alone;
