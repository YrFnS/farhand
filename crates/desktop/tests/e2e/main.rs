//! The real farhand on two private Sway desktops, used as its owner would.
//!
//! `scripts/e2e.sh` runs it. An ordinary `cargo test` ignores it, because it
//! takes minutes and a quiet computer. Where a program that it needs isn't
//! installed, it fails.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, reason = "tests")]

mod buttons;
mod dark;
mod endings;
mod eyes;
mod input;
mod language;
mod lid;
mod notes;
mod own_screen;
mod pc;
mod phone;
mod picker;
mod picture;
mod pointer;
mod screens;
mod sharing;
mod sound;
mod speed;
mod windows;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// One test at a time: each runs two desktops, and some look at the clock.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    need(&["sway", "swaymsg", "dbus-daemon"]);
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A test that didn't run is no test that passed.
fn need(programs: &[&str]) {
    for program in programs {
        let is_there = farhand_linux::testing::has(program);
        assert!(is_there, "{program} isn't installed");
    }
}
