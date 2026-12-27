//! What a Hyprland desktop offers farhand: its screens, a pointer and a
//! keyboard of our own, its clipboard and its sound. Sway shares the same
//! protocols and stands in for it in the tests.
//!
//! Everything goes through [`LinuxDesktop`]. On other systems this crate is
//! empty.
#![cfg(target_os = "linux")]

mod banner;
mod capture;
mod cards;
mod clipboard;
mod dark;
mod desktop;
mod hyprland;
mod input;
mod outputs;
mod own_screen;
mod place;
mod power;
mod screens;
mod sound;
#[cfg(any(test, feature = "testing"))]
#[allow(clippy::unwrap_used, reason = "only tests use it")]
pub mod testing;
mod wire;

pub use banner::{Banner, BannerEvent, BannerPicture, OnBanner};
pub use capture::Capture;
pub use cards::wake_targets;
pub use clipboard::LinuxClipboard;
pub use dark::Blackout;
pub use desktop::LinuxDesktop;
pub use input::LinuxInput;
pub use own_screen::mind as mind_screen;
pub use power::power;
pub use sound::PipeWireSound;
