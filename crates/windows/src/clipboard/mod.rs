//! The clipboard, watched from a thread with a window that nobody sees:
//! Windows tells windows about changes, and only a window can own what is on
//! the clipboard.

#[cfg(windows)]
mod access;
#[cfg(windows)]
mod content;
mod dib;
mod files;
mod html;
mod image;
mod text;
#[cfg(windows)]
mod watcher;

#[cfg(windows)]
pub use watcher::WindowsClipboard;
