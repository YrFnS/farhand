//! What only one system has or does its own way.

pub mod autostart;
#[cfg(windows)]
pub mod awake;
#[cfg(windows)]
pub mod console;
#[cfg(target_os = "linux")]
#[path = "grab_linux.rs"]
pub mod grab;
#[cfg(windows)]
#[path = "grab_windows.rs"]
pub mod grab;
#[cfg(target_os = "linux")]
pub mod hyprland;
#[cfg(windows)]
pub mod keyboard;
#[cfg(target_os = "linux")]
#[path = "notify_linux.rs"]
pub mod notify;
#[cfg(windows)]
#[path = "notify_windows.rs"]
pub mod notify;
#[cfg(windows)]
pub mod owner;
#[cfg(any(windows, test))]
pub mod shortcut;
#[cfg(target_os = "linux")]
pub mod signals;
