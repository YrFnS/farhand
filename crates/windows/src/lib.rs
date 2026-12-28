//! Windows 10 (21H2) and 11: the screen, the hands on it, the clipboard and
//! the sound. Elsewhere this crate is empty, but for the arithmetic when it
//! is being tested.
#![cfg(any(windows, test))]

#[cfg(windows)]
mod awake;
#[cfg(windows)]
mod build;
mod capture;
mod cards;
mod clipboard;
#[cfg(windows)]
mod clock;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod cover;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod dpi;
#[cfg(windows)]
mod errors;
mod geometry;
mod input;
mod keys;
mod loan;
#[cfg(windows)]
mod monitor_names;
#[cfg(windows)]
mod pointer_look;
#[cfg(windows)]
mod pointer_shown;
#[cfg(windows)]
mod power;
mod quiet;
#[cfg(windows)]
mod screens;
#[cfg(windows)]
mod sound;

#[cfg(windows)]
pub use capture::WindowsCapture;
#[cfg(windows)]
pub use cards::wake_targets;
#[cfg(windows)]
pub use clipboard::WindowsClipboard;
#[cfg(windows)]
pub use cover::Cover;
#[cfg(windows)]
pub use desktop::WindowsDesktop;
#[cfg(windows)]
pub use dpi::use_real_pixels;
#[cfg(windows)]
pub use input::WindowsInput;
#[cfg(windows)]
pub use pointer_look::{pointer_at, pointer_look};
#[cfg(windows)]
pub use power::{lock, power};
#[cfg(windows)]
pub use sound::WindowsSound;
