//! Linux: a captured DMA-BUF in FFmpeg's words.

use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::os::fd::BorrowedFd;
use std::os::raw::{c_int, c_void};
use std::os::unix::fs::MetadataExt;

use farhand_platform::{DmaBuf, Error, Result};
use ffmpeg_sys_next as ff;

use crate::ff::{AvFrame, BufferRef};

const fn fourcc(code: [u8; 4]) -> u32 {
    u32::from_le_bytes(code)
}

/// The formats that VAAPI maps, of those a compositor draws a screen in.
pub(crate) fn content(code: u32) -> Result<ff::AVPixelFormat> {
    const XR24: u32 = fourcc(*b"XR24");
    const AR24: u32 = fourcc(*b"AR24");
    const XB24: u32 = fourcc(*b"XB24");
    const AB24: u32 = fourcc(*b"AB24");
    const XR30: u32 = fourcc(*b"XR30");
    match code {
        XR24 => Ok(ff::AVPixelFormat::AV_PIX_FMT_BGR0),
        AR24 => Ok(ff::AVPixelFormat::AV_PIX_FMT_BGRA),
        XB24 => Ok(ff::AVPixelFormat::AV_PIX_FMT_RGB0),
        AB24 => Ok(ff::AVPixelFormat::AV_PIX_FMT_RGBA),
        XR30 => Ok(ff::AVPixelFormat::AV_PIX_FMT_X2RGB10LE),
        _ => Err(Error::Unsupported(format!(
            "the graphics card can't encode the screen's format {code:#010x}"
        ))),
    }
}

/// The planes as FFmpeg describes them. VAAPI maps only pictures that are one
/// piece of memory, but a compositor gives a descriptor for each plane, so
/// those that mean the same memory are put together.
pub(crate) fn describe(buffer: &DmaBuf) -> Result<ff::AVDRMFrameDescriptor> {
    let failed = |e: std::io::Error| Error::Failed(format!("couldn't look at the picture: {e}"));
    // SAFETY: numbers and arrays of numbers; all zeros is an empty one.
    let mut out: ff::AVDRMFrameDescriptor = unsafe { std::mem::zeroed() };
    let mut inodes = Vec::new();
    if buffer.planes.is_empty() || buffer.planes.len() > out.objects.len() {
        return Err(Error::Unsupported("the picture has an odd shape".into()));
    }
    for (i, plane) in buffer.planes.iter().enumerate() {
        // SAFETY: `buffer.owner` keeps its descriptors open.
        let fd = unsafe { BorrowedFd::borrow_raw(plane.fd) };
        let mut file = File::from(fd.try_clone_to_owned().map_err(failed)?);
        // Each DMA-BUF has an inode of its own.
        let meta = file.metadata().map_err(failed)?;
        let inode = (meta.dev(), meta.ino());
        let object = match inodes.iter().position(|&known| known == inode) {
            Some(object) => object,
            None => {
                let object = &mut out.objects[inodes.len()];
                object.fd = plane.fd;
                // The end is where a DMA-BUF says its size.
                object.size = file.seek(SeekFrom::End(0)).map_err(failed)? as usize;
                object.format_modifier = buffer.modifier;
                inodes.push(inode);
                inodes.len() - 1
            }
        };
        let described = &mut out.layers[0].planes[i];
        described.object_index = object as c_int;
        described.offset = plane.offset as isize;
        described.pitch = plane.stride as isize;
    }
    out.nb_objects = inodes.len() as c_int;
    out.nb_layers = 1;
    out.layers[0].format = buffer.fourcc;
    out.layers[0].nb_planes = buffer.planes.len() as c_int;
    Ok(out)
}

/// What a frame's buffer points to. The descriptor comes first and the owner
/// keeps its files open.
struct Lent {
    descriptor: ff::AVDRMFrameDescriptor,
    _owner: DmaBuf,
}

/// A frame that keeps `buffer` open. `frames` says which card it is on.
pub(crate) fn frame(
    buffer: &DmaBuf,
    width: u32,
    height: u32,
    frames: &BufferRef,
) -> Result<AvFrame> {
    unsafe extern "C" fn release(owner: *mut c_void, _data: *mut u8) {
        // SAFETY: `owner` is the box made below, handed over once.
        drop(unsafe { Box::from_raw(owner.cast::<Lent>()) });
    }

    let descriptor = describe(buffer)?;
    let mut frame = AvFrame::new()?;
    let lent = Box::into_raw(Box::new(Lent {
        descriptor,
        _owner: buffer.clone(),
    }));
    let raw = frame.get_mut();
    // SAFETY: the box stays where it is until `release` drops it. If no
    // buffer could be made, `release` was not and will not be called, so the
    // box is taken back here.
    unsafe {
        let data = (&raw mut (*lent).descriptor).cast::<u8>();
        let size = size_of::<ff::AVDRMFrameDescriptor>();
        raw.buf[0] = ff::av_buffer_create(
            data,
            size,
            Some(release),
            lent.cast(),
            ff::AV_BUFFER_FLAG_READONLY,
        );
        if raw.buf[0].is_null() {
            release(lent.cast(), data);
            return Err(Error::Failed("couldn't lend a picture".into()));
        }
        raw.data[0] = data;
    }
    raw.format = ff::AVPixelFormat::AV_PIX_FMT_DRM_PRIME as c_int;
    raw.width = width as c_int;
    raw.height = height as c_int;
    raw.colorspace = ff::AVColorSpace::AVCOL_SPC_RGB;
    raw.color_range = ff::AVColorRange::AVCOL_RANGE_JPEG;
    raw.hw_frames_ctx = frames.give();
    Ok(frame)
}
