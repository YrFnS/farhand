//! Encoding, decoding and sound on Windows and Linux, over the FFmpeg
//! libraries (6.1 to 9). Android has codecs of its own and doesn't use this.
//!
//! # What has to be installed
//!
//! Building needs FFmpeg's headers and libraries, a C compiler and libclang,
//! which reads the headers. Running needs FFmpeg's shared libraries and the
//! graphics card's driver.
//!
//! - **Arch**: `pacman -S ffmpeg clang pkgconf`. For the graphics card's
//!   encoder, `mesa` (AMD), `intel-media-driver` (Intel) or `nvidia-utils`
//!   (NVIDIA).
//! - **Ubuntu**: `apt install libavcodec-dev libavfilter-dev libswscale-dev
//!   clang pkg-config`.
//! - **Windows**: a *shared* build of FFmpeg 8 or newer with its `include`
//!   and `lib` folders, such as Gyan Doshi's `ffmpeg-release-full-shared`,
//!   with `FFMPEG_DIR` naming the folder that holds them. AMD's encoder can't
//!   make key frames when asked in older ones. LLVM for libclang, and the C++
//!   build tools of Visual Studio. The DLLs in the build's `bin` folder have
//!   to be on `PATH`, or next to farhand's exe.
//!
//! `cargo run --release -p farhand-media --example check_media` then shows
//! which encoders and decoders work and how fast they are.
//!
//! # How far it is
//!
//! Main memory with software codecs runs in the tests. No graphics card route
//! has run on a card yet: `d3d11` and `qsv` (Windows), `vaapi` and `drm`
//! (Linux), and the decoders on a card.

mod annexb;
mod choice;
mod codec;
mod convert;
#[cfg(windows)]
mod d3d11;
mod decoder;
#[cfg(target_os = "linux")]
mod drm;
mod encoder;
mod ff;
#[cfg(target_os = "linux")]
mod filters;
mod fit;
mod hardware;
mod order;
mod pipeline;
mod pool;
#[cfg(windows)]
mod qsv;
mod quiet;
mod rgb;
mod scale;
mod sound;
#[cfg(target_os = "linux")]
mod vaapi;

#[cfg(test)]
mod choice_tests;
#[cfg(all(test, windows))]
mod d3d11_tests;
#[cfg(all(test, target_os = "linux"))]
mod drm_tests;
#[cfg(test)]
mod fit_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod rgb_tests;
#[cfg(test)]
mod scale_tests;
#[cfg(test)]
mod sound_tests;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod video_tests;

pub use decoder::VideoDecoder;
pub use encoder::{VideoEncoder, open_encoder, open_encoder_named};
pub use ff::show_ffmpeg_log;
pub use pipeline::{Memory, OpenCapture, PipelineSource};
pub use sound::{OpusDecoder, OpusSource};
