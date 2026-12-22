//! The thinnest safe layer over the FFmpeg types this crate uses: each owns
//! its pointer and frees it once.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::Once;

use farhand_platform::{Error, Result};
use ffmpeg_sys_next as ff;

/// FFmpeg's own words for a code it returned.
pub(crate) fn reason(code: c_int) -> String {
    let mut text = [0 as c_char; 128];
    // SAFETY: the buffer is as long as is said, and av_strerror always ends
    // what it writes with a zero.
    unsafe {
        ff::av_strerror(code, text.as_mut_ptr(), text.len());
        CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned()
    }
}

/// Turns a negative code into "couldn't <doing>: <why>".
pub(crate) fn check(code: c_int, doing: &str) -> Result<c_int> {
    if code < 0 {
        return Err(Error::Failed(format!("couldn't {doing}: {}", reason(code))));
    }
    Ok(code)
}

pub(crate) fn non_null<T>(pointer: *mut T, doing: &str) -> Result<NonNull<T>> {
    NonNull::new(pointer).ok_or_else(|| Error::Failed(format!("couldn't {doing}")))
}

/// FFmpeg writes to stderr by itself, and trying an encoder that isn't there
/// makes it write a lot.
pub(crate) fn quiet() {
    static ONCE: Once = Once::new();
    // SAFETY: only sets a number.
    ONCE.call_once(|| unsafe { ff::av_log_set_level(ff::AV_LOG_FATAL) });
}

/// Lets FFmpeg say on stderr why an encoder or decoder doesn't start. For
/// finding out what a graphics card can do.
pub fn show_ffmpeg_log() {
    quiet();
    // SAFETY: only sets a number.
    unsafe { ff::av_log_set_level(ff::AV_LOG_VERBOSE) };
}

/// Sets an option of an encoder, decoder or filter. Whether it exists depends
/// on FFmpeg's version, so the answer is only whether it was taken.
///
/// # Safety
/// `target` is an object that starts with an `AVClass` pointer.
pub(crate) unsafe fn set_option(target: *mut c_void, name: &str, value: &str) -> bool {
    let (Ok(name), Ok(value)) = (CString::new(name), CString::new(value)) else {
        return false;
    };
    // SAFETY: the caller vouches for `target`; both strings outlive the call.
    unsafe { ff::av_opt_set(target, name.as_ptr(), value.as_ptr(), 0) >= 0 }
}

/// A picture, or a piece of sound. Its data is counted, so `share` is cheap.
pub(crate) struct AvFrame(NonNull<ff::AVFrame>);

impl AvFrame {
    pub fn new() -> Result<Self> {
        // SAFETY: allocates an empty frame.
        non_null(unsafe { ff::av_frame_alloc() }, "make a frame").map(Self)
    }

    /// Another handle on the same data.
    pub fn share(&self) -> Result<Self> {
        // SAFETY: the frame is valid.
        non_null(
            unsafe { ff::av_frame_clone(self.0.as_ptr()) },
            "share a frame",
        )
        .map(Self)
    }

    pub fn as_ptr(&self) -> *mut ff::AVFrame {
        self.0.as_ptr()
    }

    pub fn get(&self) -> &ff::AVFrame {
        // SAFETY: valid for as long as this wrapper, which owns it.
        unsafe { self.0.as_ref() }
    }

    pub fn get_mut(&mut self) -> &mut ff::AVFrame {
        // SAFETY: as in `get`, and `&mut self` makes it the only reference.
        unsafe { self.0.as_mut() }
    }
}

impl Drop for AvFrame {
    fn drop(&mut self) {
        let mut frame = self.0.as_ptr();
        // SAFETY: owned by this wrapper and freed once.
        unsafe { ff::av_frame_free(&mut frame) };
    }
}

/// A counted reference, here always to a device or a pool of its frames.
pub(crate) struct BufferRef(NonNull<ff::AVBufferRef>);

impl BufferRef {
    /// Takes over the reference.
    ///
    /// # Safety
    /// `buffer` is null or a reference that is the caller's to give away.
    pub unsafe fn own(buffer: *mut ff::AVBufferRef, doing: &str) -> Result<Self> {
        non_null(buffer, doing).map(Self)
    }

    pub fn as_ptr(&self) -> *mut ff::AVBufferRef {
        self.0.as_ptr()
    }

    /// A new reference for FFmpeg to keep and drop. Null if memory ran out,
    /// which FFmpeg reports itself when it is then used.
    pub fn give(&self) -> *mut ff::AVBufferRef {
        // SAFETY: the reference is valid.
        unsafe { ff::av_buffer_ref(self.0.as_ptr()) }
    }
}

impl Drop for BufferRef {
    fn drop(&mut self) {
        let mut buffer = self.0.as_ptr();
        // SAFETY: owned by this wrapper and dropped once.
        unsafe { ff::av_buffer_unref(&mut buffer) };
    }
}

/// An encoder or a decoder.
pub(crate) struct Context(NonNull<ff::AVCodecContext>);

// SAFETY: FFmpeg ties none of it to a thread. It only forbids two threads at
// once, and the methods that change it take `&mut self`.
unsafe impl Send for Context {}

impl Context {
    pub fn new(codec: *const ff::AVCodec) -> Result<Self> {
        // SAFETY: `codec` comes from one of FFmpeg's find functions.
        non_null(unsafe { ff::avcodec_alloc_context3(codec) }, "make a codec").map(Self)
    }

    pub fn as_ptr(&self) -> *mut ff::AVCodecContext {
        self.0.as_ptr()
    }

    pub fn get(&self) -> &ff::AVCodecContext {
        // SAFETY: valid for as long as this wrapper, which owns it.
        unsafe { self.0.as_ref() }
    }

    pub fn get_mut(&mut self) -> &mut ff::AVCodecContext {
        // SAFETY: as in `get`, and `&mut self` makes it the only reference.
        unsafe { self.0.as_mut() }
    }

    /// Sets an option that only this codec has.
    pub fn option(&mut self, name: &str, value: &str) -> bool {
        let options = self.get().priv_data;
        // SAFETY: a codec with options of its own keeps them in `priv_data`,
        // behind an `AVClass`; without any it is null and refused here.
        !options.is_null() && unsafe { set_option(options, name, value) }
    }

    pub fn open(&mut self, doing: &str) -> Result<()> {
        // SAFETY: the context was made for its codec, which null stands for.
        let code =
            unsafe { ff::avcodec_open2(self.0.as_ptr(), std::ptr::null(), std::ptr::null_mut()) };
        check(code, doing).map(drop)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        let mut context = self.0.as_ptr();
        // SAFETY: owned by this wrapper and freed once.
        unsafe { ff::avcodec_free_context(&mut context) };
    }
}

/// Encoded data.
pub(crate) struct Packet(NonNull<ff::AVPacket>);

// SAFETY: FFmpeg ties none of it to a thread. It only forbids two threads at
// once, and the methods that change it take `&mut self`.
unsafe impl Send for Packet {}

impl Packet {
    pub fn new() -> Result<Self> {
        // SAFETY: allocates an empty packet.
        non_null(unsafe { ff::av_packet_alloc() }, "make a packet").map(Self)
    }

    /// A copy of `bytes`, with the padding that decoders read past the end.
    pub fn fill(&mut self, bytes: &[u8]) -> Result<()> {
        let length = c_int::try_from(bytes.len())
            .map_err(|_| Error::Failed("the picture is too big to decode".into()))?;
        // SAFETY: the packet is valid. After av_new_packet it holds `length`
        // bytes of its own.
        unsafe {
            ff::av_packet_unref(self.0.as_ptr());
            check(ff::av_new_packet(self.0.as_ptr(), length), "copy a packet")?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.get().data, bytes.len());
        }
        Ok(())
    }

    pub fn as_ptr(&self) -> *mut ff::AVPacket {
        self.0.as_ptr()
    }

    pub fn get(&self) -> &ff::AVPacket {
        // SAFETY: valid for as long as this wrapper, which owns it.
        unsafe { self.0.as_ref() }
    }

    pub fn bytes(&self) -> &[u8] {
        let packet = self.get();
        if packet.data.is_null() || packet.size <= 0 {
            return &[];
        }
        // SAFETY: a packet holds `size` bytes at `data`, and nothing changes
        // them while this borrow lasts.
        unsafe { std::slice::from_raw_parts(packet.data, packet.size as usize) }
    }
}

impl Drop for Packet {
    fn drop(&mut self) {
        let mut packet = self.0.as_ptr();
        // SAFETY: owned by this wrapper and freed once.
        unsafe { ff::av_packet_free(&mut packet) };
    }
}
