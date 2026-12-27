//! What only one system has or does its own way.

#[cfg(windows)]
#[path = "admin_windows.rs"]
pub mod admin;
pub mod autostart;
#[cfg(windows)]
pub mod awake;
#[cfg(windows)]
pub mod console;
#[cfg(target_os = "linux")]
pub mod dark;
#[cfg(target_os = "linux")]
#[path = "grab_linux.rs"]
pub mod grab;
#[cfg(windows)]
#[path = "grab_windows.rs"]
pub mod grab;
#[cfg(target_os = "linux")]
pub mod hyprland;
#[cfg(windows)]
#[path = "in_front_windows.rs"]
pub mod in_front;
#[cfg(windows)]
pub mod keyboard;
#[cfg(windows)]
#[path = "kinds_windows.rs"]
pub mod kinds;
#[cfg(target_os = "linux")]
pub mod lid;
#[cfg(target_os = "linux")]
#[path = "notify_linux.rs"]
pub mod notify;
#[cfg(windows)]
#[path = "notify_windows.rs"]
pub mod notify;
#[cfg(windows)]
pub mod owner;
#[cfg(target_os = "linux")]
pub mod program;
#[cfg(windows)]
#[path = "restart_windows.rs"]
pub mod restart;
#[cfg(any(windows, test))]
pub mod shortcut;
#[cfg(target_os = "linux")]
pub mod signals;
