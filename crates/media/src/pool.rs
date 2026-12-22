//! Pictures in main memory, whose memory is used again once nobody holds
//! them. Getting fresh memory from the system for each would cost as much as
//! a copy.

use std::os::raw::c_int;
use std::ptr::NonNull;
use std::sync::Arc;

use farhand_platform::{CpuPixels, Error, PixelFormat, Plane, Result};
use ffmpeg_sys_next as ff;

use crate::ff::{AvFrame, check, non_null};

/// What the vector code of FFmpeg and of the encoders likes.
const ALIGN: c_int = 64;

pub(crate) struct PicturePool {
    pool: NonNull<ff::AVBufferPool>,
    format: ff::AVPixelFormat,
    width: u32,
    height: u32,
    size: usize,
}

impl PicturePool {
    pub fn new(format: ff::AVPixelFormat, width: u32, height: u32) -> Result<Self> {
        // SAFETY: only computes a size, and refuses sizes that make no sense.
        let size =
            unsafe { ff::av_image_get_buffer_size(format, width as c_int, height as c_int, ALIGN) };
        let size = check(size, "make room for a picture")? as usize;
        // SAFETY: a pool of buffers that start as zeros, so all of a buffer
        // can be read at any time, the gaps between rows too.
        let pool = unsafe { ff::av_buffer_pool_init(size, Some(ff::av_buffer_allocz)) };
        Ok(Self {
            pool: non_null(pool, "make room for pictures")?,
            format,
            width,
            height,
            size,
        })
    }

    pub fn holds(&self, format: ff::AVPixelFormat, width: u32, height: u32) -> bool {
        self.format == format && self.width == width && self.height == height
    }

    /// A picture nobody else holds, with anything in it.
    pub fn get(&self) -> Result<AvFrame> {
        let mut frame = AvFrame::new()?;
        let raw = frame.get_mut();
        raw.format = self.format as c_int;
        raw.width = self.width as c_int;
        raw.height = self.height as c_int;
        // SAFETY: the pool is valid. The planes are laid out in the buffer's
        // `size` bytes, which were computed for this format, size and
        // alignment.
        unsafe {
            raw.buf[0] = ff::av_buffer_pool_get(self.pool.as_ptr());
            let buffer = non_null(raw.buf[0], "get room for a picture")?;
            debug_assert!(buffer.as_ref().size >= self.size);
            check(
                ff::av_image_fill_arrays(
                    raw.data.as_mut_ptr(),
                    raw.linesize.as_mut_ptr(),
                    buffer.as_ref().data,
                    self.format,
                    raw.width,
                    raw.height,
                    ALIGN,
                ),
                "lay out a picture",
            )?;
        }
        Ok(frame)
    }
}

impl Drop for PicturePool {
    fn drop(&mut self) {
        let mut pool = self.pool.as_ptr();
        // SAFETY: owned by this wrapper. FFmpeg keeps the pool until the last
        // picture from it is let go of.
        unsafe { ff::av_buffer_pool_uninit(&mut pool) };
    }
}

/// A picture from a [`PicturePool`] that is finished and only read from now.
struct Finished(AvFrame);

// SAFETY: nothing writes to the picture any more, and FFmpeg counts its
// buffer and gives it back to the pool with atomic operations.
unsafe impl Send for Finished {}
// SAFETY: as above; the only method hands out shared bytes.
unsafe impl Sync for Finished {}

impl AsRef<[u8]> for Finished {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: a frame from the pool has one buffer in `buf[0]`, all of it
        // initialized, and `self` keeps it.
        unsafe {
            let buffer = &*self.0.get().buf[0];
            std::slice::from_raw_parts(buffer.data, buffer.size)
        }
    }
}

/// Gives a picture from a [`PicturePool`] away without a copy.
pub(crate) fn finish(frame: AvFrame) -> Result<CpuPixels> {
    let raw = frame.get();
    let (format, planes) = if raw.format == ff::AVPixelFormat::AV_PIX_FMT_NV12 as c_int {
        (PixelFormat::Nv12, 2)
    } else if raw.format == ff::AVPixelFormat::AV_PIX_FMT_YUV420P as c_int {
        (PixelFormat::I420, 3)
    } else {
        return Err(Error::Failed("a picture came out in an odd format".into()));
    };
    let planes = (0..planes)
        .map(|i| Plane {
            offset: raw.data[i] as usize - raw.data[0] as usize,
            stride: raw.linesize[i] as usize,
        })
        .collect();
    Ok(CpuPixels {
        format,
        planes,
        bytes: Arc::new(Finished(frame)),
    })
}
