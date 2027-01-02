//! Whole nodes against each other in one process, over the real network
//! stack, with a made-up system under each.
#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the one event it is about"
)]

mod asks;
mod away;
mod browse;
mod clipboard;
mod dark_screen;
mod door;
mod fake;
mod fake_dark;
mod fake_sound;
mod guard;
mod hostile;
mod input;
mod knock;
mod log;
mod looks;
mod network;
mod own_screen;
mod pairing;
mod pointer;
mod raw;
mod restart;
mod sessions;
mod setup;
mod transfers;
mod video;
