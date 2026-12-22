//! Windows: Intel's library reads the same Direct3D 11 textures, but FFmpeg
//! must first describe each of them to it.

use std::os::raw::c_int;

use farhand_platform::{Frame, GpuTexture, Result};
use ffmpeg_sys_next as ff;

use crate::d3d11;
use crate::ff::{AvFrame, BufferRef, check};

pub(crate) struct Processor {
    inner: d3d11::Processor,
    frames: BufferRef,
}

/// FFmpeg before 8 describes only pictures that are all made at once. These
/// are the last one, the next one and what the encoder still holds, twice.
const PICTURES: c_int = 6;

const MAP: c_int = ff::AV_HWFRAME_MAP_READ as c_int | ff::AV_HWFRAME_MAP_DIRECT as c_int;

impl Processor {
    pub fn new(frame: &Frame, texture: &GpuTexture, size: (u32, u32)) -> Result<Self> {
        Self::with(frame, texture, size, 0).or_else(|_| Self::with(frame, texture, size, PICTURES))
    }

    fn with(frame: &Frame, texture: &GpuTexture, size: (u32, u32), count: c_int) -> Result<Self> {
        const DOING: &str = "use Intel's encoder on the screen's graphics card";
        let inner = d3d11::Processor::new(frame, texture, size, count)?;
        let textures = inner.frames();
        let mut device = std::ptr::null_mut();
        let mut frames = std::ptr::null_mut();
        // SAFETY: a started frames context has its device in `device_ref`.
        // Each new reference is ours when its call succeeds.
        unsafe {
            let context = (*textures.as_ptr()).data.cast::<ff::AVHWFramesContext>();
            check(
                ff::av_hwdevice_ctx_create_derived(
                    &mut device,
                    ff::AVHWDeviceType::AV_HWDEVICE_TYPE_QSV,
                    (*context).device_ref,
                    0,
                ),
                DOING,
            )?;
            let device = BufferRef::own(device, DOING)?;
            check(
                ff::av_hwframe_ctx_create_derived(
                    &mut frames,
                    ff::AVPixelFormat::AV_PIX_FMT_QSV,
                    device.as_ptr(),
                    textures.as_ptr(),
                    MAP,
                ),
                DOING,
            )?;
            let frames = BufferRef::own(frames, DOING)?;
            Ok(Self { inner, frames })
        }
    }

    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        let texture = self.inner.convert(frame)?;
        let mut surface = AvFrame::new()?;
        surface.get_mut().format = ff::AVPixelFormat::AV_PIX_FMT_QSV as c_int;
        surface.get_mut().hw_frames_ctx = self.frames.give();
        // SAFETY: both frames are valid and `texture` is from the pool that
        // `frames` was derived from. The mapping keeps a reference to it.
        let code = unsafe { ff::av_hwframe_map(surface.as_ptr(), texture.as_ptr(), MAP) };
        check(code, "hand the picture to Intel's encoder")?;
        Ok(surface)
    }

    pub fn frames(&self) -> &BufferRef {
        &self.frames
    }
}
