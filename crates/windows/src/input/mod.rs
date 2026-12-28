//! Hands on the PC: mouse, keyboard, fingers.

#[cfg(windows)]
mod blocked;
mod fingers;
#[cfg(windows)]
mod owed;
#[cfg(windows)]
mod post;
#[cfg(windows)]
mod sink;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod touch;

#[cfg(windows)]
pub use blocked::on_a_secure_desktop;
#[cfg(windows)]
pub use sink::WindowsInput;
#[cfg(windows)]
pub use system::nudge;
