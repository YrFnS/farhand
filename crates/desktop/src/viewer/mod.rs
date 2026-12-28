//! Looking at another device: one window for each session.

mod acts;
mod cursor;
mod decode;
mod gpu;
mod gpu_start;
mod link;
mod mouse;
mod overlay;
mod paint;
mod planes;
mod pointer;
mod rows;
mod screen;
mod session;
mod soft;
mod twins;
mod window;

pub use decode::close_all as close_decoders;
pub use screen::{Quality, Wants};
pub use window::{Viewers, make_window};
