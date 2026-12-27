//! The Kotlin `HostBackend` and what it opens, as the core knows them.

use std::cell::Cell;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use farhand_platform::{
    AudioPacket, AudioSource, Clipboard, Darkness, EncodedPicture, Error as PlatformError,
    HostBackend, InputSink, OnLight, Place, Result, VideoSource,
};
use farhand_proto::{AudioParams, Screen, VideoParams, VideoRequest};
use jni::Env;
use jni::objects::{JByteBuffer, JObject};
use jni::refs::Global;

use crate::clipboard::Board;
use crate::clock::Clock;
use crate::convert::{FromJava, ToJava, from_list, int, long, optional_text};
use crate::error::Error;
use crate::input::Hands;
use crate::java::{
    JAudioSource, JBuffer, JClipboard, JDarkness, JEncodedPicture, JEncodedSound, JHostBackend,
    JInputSink, JVideoSource,
};
use crate::jvm;

pub struct Backend {
    java: Global<JHostBackend<'static>>,
    /// Kept, because what `watch` was given has to be called for as long as
    /// the backend lives, and the core asks for the clipboard anew each time.
    clipboard: OnceLock<Arc<Board>>,
}

impl Backend {
    pub fn new(env: &mut Env<'_>, java: &JObject<'_>) -> Result<Self, Error> {
        let java = env.new_cast_global_ref::<JHostBackend<'_>>(java)?;
        Ok(Self {
            java,
            clipboard: OnceLock::new(),
        })
    }
}

impl HostBackend for Backend {
    fn screens(&self) -> Result<Vec<Screen>> {
        jvm::call(|env| {
            let screens = self.java.screens(env)?;
            from_list(env, &screens)
        })
    }

    fn places(&self) -> Result<Vec<Place>> {
        jvm::call(|env| {
            let places = self.java.places(env)?;
            from_list(env, &places)
        })
    }

    /// Without its helper it says so when it is asked for one.
    fn darkens(&self) -> bool {
        true
    }

    fn darken(&self, on_light: OnLight) -> Result<Box<dyn Darkness>> {
        let java = jvm::call(|env| {
            let dark = self.java.darken(env)?;
            Ok(env.new_cast_global_ref::<JDarkness<'_>>(&dark)?)
        })?;
        let dark = Dark(Arc::new(java));
        let java = Arc::clone(&dark.0);
        let waits = std::thread::Builder::new()
            .name("farhand-dark".into())
            .spawn(move || {
                let why = jvm::call(|env| {
                    let why = java.hold(env)?;
                    optional_text(env, &why)
                });
                match why {
                    Ok(None) => {}
                    Ok(Some(why)) => on_light(PlatformError::Lost(why)),
                    Err(error) => on_light(error),
                }
            });
        // Its drop lights the screen again.
        waits.map_err(|error| PlatformError::Failed(error.to_string()))?;
        Ok(Box::new(dark))
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        let java = jvm::call(|env| {
            let request = request.to_java(env)?;
            let source = self.java.open_video(env, &request)?;
            Ok(env.new_cast_global_ref::<JVideoSource<'_>>(&source)?)
        })?;
        // From here on it is closed when anything goes wrong.
        let java = Picture(java);
        let params = Cell::new(java.params()?);
        Ok(Box::new(Video { java, params }))
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        let java = jvm::call(|env| {
            let sink = self.java.open_input(env)?;
            Ok(env.new_cast_global_ref::<JInputSink<'_>>(&sink)?)
        })?;
        Ok(Box::new(Hands::new(java)))
    }

    fn open_audio(&self) -> Result<Box<dyn AudioSource>> {
        let java = jvm::call(|env| {
            let source = self.java.open_audio(env)?;
            Ok(env.new_cast_global_ref::<JAudioSource<'_>>(&source)?)
        })?;
        let java = Sound(java);
        let params = Cell::new(java.params()?);
        Ok(Box::new(Audio { java, params }))
    }

    fn clipboard(&self) -> Option<Arc<dyn Clipboard>> {
        if let Some(clipboard) = self.clipboard.get() {
            return Some(clipboard.clone());
        }
        let java = jvm::call(|env| {
            let clipboard = self.java.clipboard(env)?;
            if clipboard.is_null() {
                return Ok(None);
            }
            Ok(Some(env.new_cast_global_ref::<JClipboard<'_>>(&clipboard)?))
        });
        let board = Arc::new(Board::new(java.ok().flatten()?));
        Some(self.clipboard.get_or_init(|| board).clone())
    }
}

/// Closes the Kotlin side when it goes away.
struct Picture(Global<JVideoSource<'static>>);

impl Picture {
    fn params(&self) -> Result<VideoParams> {
        jvm::call(|env| {
            let params = self.0.params(env)?;
            VideoParams::from_java(env, &params)
        })
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let _ = jvm::call(|env| Ok(self.0.close(env)?));
    }
}

struct Video {
    java: Picture,
    /// The last answer, for when Kotlin can't give one. `next` then says why.
    params: Cell<VideoParams>,
}

impl VideoSource for Video {
    fn params(&self) -> VideoParams {
        if let Ok(params) = self.java.params() {
            self.params.set(params);
        }
        self.params.get()
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<EncodedPicture>> {
        jvm::call(|env| {
            let picture = self.java.0.next(env, micros(timeout))?;
            if picture.is_null() {
                return Ok(None);
            }
            let picture = env.as_cast::<JEncodedPicture<'_>>(&picture)?;
            let data = picture.get_data(env)?;
            let captured = picture.get_captured_nanos(env)?;
            let encoded = picture.get_encoded_nanos(env)?;
            let clock = Clock::of_the_app(env)?;
            Ok(Some(EncodedPicture {
                key: picture.get_key(env)?,
                captured: clock.instant(captured),
                encoded: clock.instant(encoded),
                bytes: bytes_of(env, &data)?,
            }))
        })
    }

    fn request_key_frame(&mut self) {
        let _ = jvm::call(|env| Ok(self.java.0.request_key_frame(env)?));
    }

    fn set_bitrate(&mut self, kbps: u32) {
        let _ = jvm::call(|env| Ok(self.java.0.set_bitrate(env, int(kbps))?));
    }

    fn set_paused(&mut self, paused: bool) {
        let _ = jvm::call(|env| Ok(self.java.0.set_paused(env, paused)?));
    }
}

/// Closes the Kotlin side when it goes away, which locks the phone unless its
/// screen was lit before.
struct Dark(Arc<Global<JDarkness<'static>>>);

impl Darkness for Dark {
    fn light(self: Box<Self>) {
        let _ = jvm::call(|env| Ok(self.0.light(env)?));
    }
}

impl Drop for Dark {
    fn drop(&mut self) {
        let _ = jvm::call(|env| Ok(self.0.close(env)?));
    }
}

/// Closes the Kotlin side when it goes away.
struct Sound(Global<JAudioSource<'static>>);

impl Sound {
    fn params(&self) -> Result<AudioParams> {
        jvm::call(|env| {
            let params = self.0.params(env)?;
            AudioParams::from_java(env, &params)
        })
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = jvm::call(|env| Ok(self.0.close(env)?));
    }
}

struct Audio {
    java: Sound,
    params: Cell<AudioParams>,
}

impl AudioSource for Audio {
    fn params(&self) -> AudioParams {
        if let Ok(params) = self.java.params() {
            self.params.set(params);
        }
        self.params.get()
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<AudioPacket>> {
        jvm::call(|env| {
            let sound = self.java.0.next(env, micros(timeout))?;
            if sound.is_null() {
                return Ok(None);
            }
            let sound = env.as_cast::<JEncodedSound<'_>>(&sound)?;
            let data = sound.get_data(env)?;
            let captured = sound.get_captured_nanos(env)?;
            Ok(Some(AudioPacket {
                captured: Clock::of_the_app(env)?.instant(captured),
                bytes: bytes_of(env, &data)?,
            }))
        })
    }
}

fn micros(timeout: Duration) -> i64 {
    long(u64::try_from(timeout.as_micros()).unwrap_or(u64::MAX))
}

/// Copies a direct buffer from its position to its limit.
fn bytes_of(env: &mut Env<'_>, buffer: &JByteBuffer<'_>) -> Result<Vec<u8>, Error> {
    let bounds = env.as_cast::<JBuffer<'_>>(buffer)?;
    let position = usize::try_from(bounds.position(env)?);
    let limit = usize::try_from(bounds.limit(env)?);
    let outside = || Error::Text("the encoder gave a buffer that can't be read".into());
    let (Ok(position), Ok(limit)) = (position, limit) else {
        return Err(outside());
    };
    if position == limit {
        return Ok(Vec::new());
    }
    // Both fail for a buffer that isn't direct.
    let start = env
        .get_direct_buffer_address(buffer)
        .map_err(|_| outside())?;
    let capacity = env
        .get_direct_buffer_capacity(buffer)
        .map_err(|_| outside())?;
    if position > limit || limit > capacity {
        return Err(outside());
    }
    // SAFETY: the JVM says that `capacity` bytes lie at `start`, and the range
    // was checked against it. `buffer` keeps them alive, and Kotlin promises
    // not to write to them before the next call to `next`.
    let bytes = unsafe { std::slice::from_raw_parts(start.add(position), limit - position) };
    Ok(bytes.to_vec())
}
