//! Pictures in main memory: from any format and size to the one an encoder
//! or the screen wants.

use std::os::raw::{c_int, c_void};
use std::ptr::NonNull;
use std::sync::Arc;

use farhand_platform::{CpuPixels, Error, PixelFormat, Plane, Result};
use ffmpeg_sys_next as ff;

use crate::ff::{AvFrame, check, non_null, set_option};

/// How a picture's numbers stand for colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Colours {
    /// One of FFmpeg's `SWS_CS_` numbers.
    pub matrix: c_int,
    pub full_range: bool,
}

impl Colours {
    /// What every encoded picture and every YUV frame in farhand uses.
    pub const VIDEO: Self = Self {
        matrix: ff::SWS_CS_ITU709,
        full_range: false,
    };
    /// Red, green and blue. The matrix isn't used.
    pub const RGB: Self = Self {
        matrix: ff::SWS_CS_ITU709,
        full_range: true,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Side {
    pub format: ff::AVPixelFormat,
    pub width: u32,
    pub height: u32,
    pub colours: Colours,
}

pub(crate) struct Scaler {
    context: NonNull<ff::SwsContext>,
    pub from: Side,
    pub to: Side,
}

impl Scaler {
    pub fn new(from: Side, to: Side) -> Result<Self> {
        // SAFETY: allocates a context with the defaults.
        let context = non_null(unsafe { ff::sws_alloc_context() }, "make a scaler")?;
        let scaler = Self { context, from, to };
        let raw = context.as_ptr().cast::<c_void>();
        // Bicubic keeps small text readable. When the size stays there is
        // only colour to halve, which bilinear does in half the time.
        let same_size = from.width == to.width && from.height == to.height;
        let flags = if same_size { "bilinear" } else { "bicubic" };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        for (name, value) in [
            ("srcw", from.width.to_string()),
            ("srch", from.height.to_string()),
            ("src_format", (from.format as c_int).to_string()),
            ("dstw", to.width.to_string()),
            ("dsth", to.height.to_string()),
            ("dst_format", (to.format as c_int).to_string()),
            ("sws_flags", flags.to_string()),
            ("threads", threads.to_string()),
        ] {
            // SAFETY: a scaler's context starts with its `AVClass`.
            if !unsafe { set_option(raw, name, &value) } {
                return Err(Error::Failed(format!("the scaler doesn't take {name}")));
            }
        }
        // SAFETY: the context is valid and starts here, once. The tables are
        // FFmpeg's own, which it copies.
        unsafe {
            check(
                ff::sws_init_context(context.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut()),
                "start the scaler",
            )?;
            // Starting sets old television's colours, so ours come after.
            // It refuses pictures that need none, which is no matter.
            let full = |side: Side| c_int::from(side.colours.full_range);
            ff::sws_setColorspaceDetails(
                context.as_ptr(),
                ff::sws_getCoefficients(from.colours.matrix),
                full(from),
                ff::sws_getCoefficients(to.colours.matrix),
                full(to),
                0,
                1 << 16,
                1 << 16,
            );
        }
        Ok(scaler)
    }

    /// Both frames have the formats and sizes this was made for, and `to` is
    /// one that nobody else holds.
    pub fn run(&mut self, from: &AvFrame, to: &mut AvFrame) -> Result<()> {
        for (frame, side) in [(from, self.from), (to, self.to)] {
            let raw = frame.get();
            if raw.format != side.format as c_int
                || raw.width != side.width as c_int
                || raw.height != side.height as c_int
            {
                return Err(Error::Failed("a picture has another size now".into()));
            }
        }
        // SAFETY: both frames are valid, hold their data in counted buffers
        // and were just checked against the context's formats and sizes.
        let code = unsafe {
            if self.from == self.to {
                // The scaler would lose the colours of NV12 here.
                ff::av_frame_copy(to.as_ptr(), from.as_ptr())
            } else {
                ff::sws_scale_frame(self.context.as_ptr(), to.as_ptr(), from.as_ptr())
            }
        };
        check(code, "convert a picture").map(drop)
    }
}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: owned by this wrapper and freed once.
        unsafe { ff::sws_freeContext(self.context.as_ptr()) };
    }
}

/// FFmpeg's name for a format, and each plane's bytes in a row and rows.
fn layout(
    format: PixelFormat,
    width: u32,
    height: u32,
) -> (ff::AVPixelFormat, Vec<(usize, usize)>) {
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    match format {
        PixelFormat::Bgrx => (ff::AVPixelFormat::AV_PIX_FMT_BGR0, vec![(w * 4, h)]),
        PixelFormat::Rgbx => (ff::AVPixelFormat::AV_PIX_FMT_RGB0, vec![(w * 4, h)]),
        PixelFormat::Nv12 => (
            ff::AVPixelFormat::AV_PIX_FMT_NV12,
            vec![(w, h), (cw * 2, ch)],
        ),
        PixelFormat::I420 => (
            ff::AVPixelFormat::AV_PIX_FMT_YUV420P,
            vec![(w, h), (cw, ch), (cw, ch)],
        ),
    }
}

pub(crate) fn side_of(pixels: &CpuPixels, width: u32, height: u32) -> Side {
    let colours = match pixels.format {
        PixelFormat::Bgrx | PixelFormat::Rgbx => Colours::RGB,
        PixelFormat::Nv12 | PixelFormat::I420 => Colours::VIDEO,
    };
    Side {
        format: layout(pixels.format, width, height).0,
        width,
        height,
        colours,
    }
}

type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// Checks that the bytes hold the picture, and says where it ends in them.
pub(crate) fn end_of(pixels: &CpuPixels, width: u32, height: u32) -> Result<usize> {
    let (_, rows) = layout(pixels.format, width, height);
    let wrong = || Error::Failed("a picture is smaller than its size says".into());
    if rows.len() != pixels.planes.len() || width == 0 || height == 0 {
        return Err(wrong());
    }
    let mut end = 0;
    for (plane, &(row, count)) in pixels.planes.iter().zip(&rows) {
        let last = plane.stride.checked_mul(count - 1);
        let plane_end = last
            .and_then(|n| n.checked_add(plane.offset)?.checked_add(row))
            .ok_or_else(wrong)?;
        if plane.stride < row {
            return Err(wrong());
        }
        end = end.max(plane_end);
    }
    if end > (*pixels.bytes).as_ref().len() {
        return Err(wrong());
    }
    Ok(end)
}

/// Lends a picture to FFmpeg without a copy. The frame keeps the bytes alive.
pub(crate) fn lend(pixels: &CpuPixels, width: u32, height: u32) -> Result<AvFrame> {
    let end = end_of(pixels, width, height)?;
    let (format, rows) = layout(pixels.format, width, height);
    let bytes = (*pixels.bytes).as_ref();
    // Vector code reads whole blocks, so past the end of a row whose length
    // isn't a multiple of one. Past the end of the memory that would crash.
    let uneven = rows.iter().any(|(row, _)| !row.is_multiple_of(64));
    if uneven && bytes.len() - end < 64 {
        let mut padded = Vec::with_capacity(end + 64);
        padded.extend_from_slice(&bytes[..end]);
        padded.resize(end + 64, 0);
        return wrap(Arc::new(padded), format, &pixels.planes, width, height);
    }
    wrap(
        Arc::clone(&pixels.bytes),
        format,
        &pixels.planes,
        width,
        height,
    )
}

fn wrap(
    bytes: Bytes,
    format: ff::AVPixelFormat,
    planes: &[Plane],
    width: u32,
    height: u32,
) -> Result<AvFrame> {
    unsafe extern "C" fn release(owner: *mut c_void, _data: *mut u8) {
        // SAFETY: `owner` is the box made below, handed over once.
        drop(unsafe { Box::from_raw(owner.cast::<Bytes>()) });
    }

    let mut frame = AvFrame::new()?;
    let slice = (*bytes).as_ref();
    // FFmpeg only reads a buffer that is marked read-only.
    let (start, size) = (slice.as_ptr().cast_mut(), slice.len());
    let owner = Box::into_raw(Box::new(bytes)).cast::<c_void>();
    let raw = frame.get_mut();
    // SAFETY: the bytes stay where they are until `release` drops their
    // owner. If no buffer could be made, `release` was not and will not be
    // called, so the owner is taken back here.
    unsafe {
        raw.buf[0] = ff::av_buffer_create(
            start,
            size,
            Some(release),
            owner,
            ff::AV_BUFFER_FLAG_READONLY,
        );
        if raw.buf[0].is_null() {
            release(owner, start);
            return Err(Error::Failed("couldn't lend a picture".into()));
        }
    }
    raw.format = format as c_int;
    raw.width = width as c_int;
    raw.height = height as c_int;
    for (i, plane) in planes.iter().enumerate() {
        // SAFETY: `lend` checked that each plane lies inside the bytes.
        raw.data[i] = unsafe { start.add(plane.offset) };
        raw.linesize[i] = c_int::try_from(plane.stride)
            .map_err(|_| Error::Failed("a picture's rows are too long".into()))?;
    }
    Ok(frame)
}
