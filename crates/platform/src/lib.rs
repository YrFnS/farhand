//! What farhand needs from an operating system, as traits. The core crate
//! holds these and never knows which system is under them.
//!
//! Every trait is synchronous. The core gives each stream a thread of its
//! own, opens the source or sink on that thread and drops it there, so an
//! implementation may hold things that can't change threads. Only
//! [`HostBackend`] and [`Clipboard`] are shared between threads.

mod audio;
mod clipboard;
mod codec;
mod error;
mod frame;
mod host;
mod input;

pub use audio::{AudioPacket, AudioSource, CHANNELS, SAMPLE_RATE, Sound, SoundCapture};
pub use clipboard::{Clipboard, Copied, OnClipboard};
pub use codec::{Decoder, EncodedPicture, Encoder, EncoderSetup};
pub use error::{Error, Result};
pub use frame::{CpuPixels, DmaBuf, DmaBufPlane, Frame, GpuTexture, PixelFormat, Pixels, Plane};
pub use host::{
    CaptureOptions, Darkness, HostBackend, OnLight, Place, PointerShape, ScreenCapture, VideoSource,
};
pub use input::InputSink;
