//! What the graphics card routes share. None of this has run on a real card
//! yet; each call was checked against FFmpeg's headers and sources.

use std::ffi::CString;
use std::os::raw::c_int;

use farhand_platform::Result;
use ffmpeg_sys_next as ff;

use crate::ff::{AvFrame, BufferRef, check};

/// Opens a device by its kind and, on Linux, its render node.
pub(crate) fn device(kind: ff::AVHWDeviceType, card: Option<&CString>) -> Result<BufferRef> {
    let mut device = std::ptr::null_mut();
    let card = card.map_or(std::ptr::null(), |card| card.as_ptr());
    // SAFETY: `card` is null or a string that outlives the call.
    let code =
        unsafe { ff::av_hwdevice_ctx_create(&mut device, kind, card, std::ptr::null_mut(), 0) };
    check(code, "open the graphics card")?;
    // SAFETY: on success the reference is ours.
    unsafe { BufferRef::own(device, "open the graphics card") }
}

/// What a pool of pictures on a card holds.
pub(crate) struct Kind {
    /// How the frames are handed around, as `AV_PIX_FMT_VAAPI`.
    pub format: ff::AVPixelFormat,
    /// What is in them, as `AV_PIX_FMT_NV12`.
    pub content: ff::AVPixelFormat,
    pub width: u32,
    pub height: u32,
    /// 0 makes them one by one.
    pub count: c_int,
}

/// A pool of pictures on `device`. `adjust` may set what only that kind of
/// device has, in the context's `hwctx`.
pub(crate) fn frames(
    device: &BufferRef,
    kind: &Kind,
    adjust: impl FnOnce(&mut ff::AVHWFramesContext),
) -> Result<BufferRef> {
    const DOING: &str = "make pictures on the graphics card";
    // SAFETY: the device is valid. The new context is only ours until it is
    // started, and its `data` is an AVHWFramesContext, as documented.
    unsafe {
        let frames = BufferRef::own(ff::av_hwframe_ctx_alloc(device.as_ptr()), DOING)?;
        let context = &mut *(*frames.as_ptr()).data.cast::<ff::AVHWFramesContext>();
        context.format = kind.format;
        context.sw_format = kind.content;
        context.width = kind.width as c_int;
        context.height = kind.height as c_int;
        context.initial_pool_size = kind.count;
        adjust(context);
        check(ff::av_hwframe_ctx_init(frames.as_ptr()), DOING)?;
        Ok(frames)
    }
}

/// A picture from the pool, with anything in it.
pub(crate) fn frame(frames: &BufferRef) -> Result<AvFrame> {
    let frame = AvFrame::new()?;
    // SAFETY: the pool is started and the frame is empty.
    let code = unsafe { ff::av_hwframe_get_buffer(frames.as_ptr(), frame.as_ptr(), 0) };
    check(code, "get a picture on the graphics card")?;
    Ok(frame)
}

/// Copies between a card and main memory.
pub(crate) fn copy(from: &AvFrame, to: &AvFrame) -> Result<()> {
    // SAFETY: both frames are valid and hold their data, one of them on a
    // card; FFmpeg checks that they fit together.
    let code = unsafe { ff::av_hwframe_transfer_data(to.as_ptr(), from.as_ptr(), 0) };
    check(code, "copy a picture to or from the graphics card").map(drop)
}
