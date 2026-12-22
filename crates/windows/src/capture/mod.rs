//! Pictures of a screen.

#[cfg(windows)]
mod canvas;
mod changes;
#[cfg(windows)]
mod duplication;
#[cfg(windows)]
mod gpu;
mod pace;
mod pointer_shape;
mod pool;
#[cfg(windows)]
mod source;
mod turn;

#[cfg(windows)]
pub use source::WindowsCapture;
