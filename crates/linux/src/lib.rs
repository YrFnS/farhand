//! What a Hyprland desktop offers farhand: its screens, a pointer and a
//! keyboard of our own, and its clipboard. Sway shares the same
//! protocols and stands in for it in the tests.
//!
//! Everything goes through [`LinuxDesktop`]. On other systems this crate is
//! empty.
#![cfg(target_os = "linux")]

mod capture;
mod clipboard;
mod desktop;
mod hyprland;
mod input;
mod outputs;
mod place;
mod screens;
#[cfg(test)]
mod testing;
mod wire;

pub use capture::Capture;
pub use clipboard::LinuxClipboard;
pub use desktop::LinuxDesktop;
pub use input::LinuxInput;
