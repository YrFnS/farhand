//! Windows: a captured Direct3D 11 texture is scaled and turned into NV12 by
//! the graphics card's video processor, into a texture its encoder reads.

use std::mem::ManuallyDrop;
use std::os::raw::c_int;

use farhand_platform::{Error, Frame, GpuTexture, PixelFormat, Pixels, Result};
use ffmpeg_sys_next as ff;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_TEX2D_VPIV, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11Texture2D, ID3D11VideoContext1,
    ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_RATIONAL,
};
use windows::core::{BOOL, Interface};

use crate::ff::{AvFrame, BufferRef, check};
use crate::hardware::{self, Kind};

pub(crate) struct Processor {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    shapes: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// NV12 textures on the captured texture's own device.
    frames: BufferRef,
}

fn failed(doing: &'static str) -> impl FnOnce(windows::core::Error) -> Error {
    move |e| Error::Failed(format!("couldn't {doing}: {e}"))
}

/// The capture's own device as FFmpeg knows devices, so that nothing has to
/// be shared between two.
fn wrap(texture: &GpuTexture) -> Result<(ID3D11Device, BufferRef)> {
    const DOING: &str = "use the screen's graphics card";
    // SAFETY: `device` is a live ID3D11Device while `texture` is borrowed;
    // `cloned` adds a reference, so what we keep outlives it.
    let device = unsafe { ID3D11Device::from_raw_borrowed(&texture.device) }
        .cloned()
        .ok_or_else(|| Error::Failed(format!("couldn't {DOING}")))?;
    // SAFETY: the new context is ours until it is started, and for this kind
    // of device `hwctx` is an AVD3D11VADeviceContext, as documented. FFmpeg
    // releases the reference that `into_raw` gives it.
    let wrapped = unsafe {
        let kind = ff::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA;
        let wrapped = BufferRef::own(ff::av_hwdevice_ctx_alloc(kind), DOING)?;
        let context = (*wrapped.as_ptr()).data.cast::<ff::AVHWDeviceContext>();
        let inner = (*context).hwctx.cast::<ff::AVD3D11VADeviceContext>();
        (*inner).device = device.clone().into_raw().cast();
        check(ff::av_hwdevice_ctx_init(wrapped.as_ptr()), DOING)?;
        wrapped
    };
    Ok((device, wrapped))
}

/// Whether the card that a picture is on has stopped for good, because its
/// driver crashed or was replaced.
pub(crate) fn is_gone(frame: &Frame) -> bool {
    let Pixels::Texture(texture) = &frame.pixels else {
        return false;
    };
    // SAFETY: `device` is a live ID3D11Device while `frame` is borrowed.
    let device = unsafe { ID3D11Device::from_raw_borrowed(&texture.device) };
    // SAFETY: takes nothing. An error is the reason, so none is good news.
    device.is_some_and(|device| unsafe { device.GetDeviceRemovedReason() }.is_err())
}

impl Processor {
    /// `count` is how many pictures to make at once. 0 makes them one by one,
    /// so that each is a texture of its own in every version of FFmpeg.
    pub fn new(
        frame: &Frame,
        texture: &GpuTexture,
        (width, height): (u32, u32),
        count: c_int,
    ) -> Result<Self> {
        let (device, wrapped) = wrap(texture)?;
        let kind = Kind {
            format: ff::AVPixelFormat::AV_PIX_FMT_D3D11,
            content: ff::AVPixelFormat::AV_PIX_FMT_NV12,
            width,
            height,
            count,
        };
        let frames = hardware::frames(&wrapped, &kind, |context| {
            let inner = context.hwctx.cast::<ff::AVD3D11VAFramesContext>();
            // The video processor draws into it.
            // SAFETY: for this kind of device `hwctx` is that struct.
            unsafe { (*inner).BindFlags = D3D11_BIND_RENDER_TARGET.0 as u32 };
        })?;

        let doing = "set up the graphics card's video processor";
        let video: ID3D11VideoDevice = device.cast().map_err(failed(doing))?;
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let shape = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: frame.width,
            InputHeight: frame.height,
            OutputFrameRate: rate,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        let from = match texture.format {
            PixelFormat::Bgrx | PixelFormat::Rgbx => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            PixelFormat::Nv12 | PixelFormat::I420 => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
        };
        // SAFETY: plain calls on live objects of one device, with a
        // description that outlives them.
        unsafe {
            let context: ID3D11VideoContext1 = device
                .GetImmediateContext()
                .and_then(|context| context.cast())
                .map_err(failed(doing))?;
            let shapes = video
                .CreateVideoProcessorEnumerator(&shape)
                .map_err(failed(doing))?;
            let processor = video
                .CreateVideoProcessor(&shapes, 0)
                .map_err(failed(doing))?;
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, from);
            context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            // No sharpening or noise removal of the driver's own.
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            Ok(Self {
                device: video,
                context,
                shapes,
                processor,
                frames,
            })
        }
    }

    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        const DOING: &str = "scale the screen's picture on the graphics card";
        let Pixels::Texture(texture) = &frame.pixels else {
            return Err(Error::Failed(
                "the screen's picture changed its kind".into(),
            ));
        };
        let to = hardware::frame(&self.frames)?;
        // For AV_PIX_FMT_D3D11, `data[0]` is the texture and `data[1]` the
        // slice. An output view of the plain kind has only the first slice.
        if !to.get().data[1].is_null() {
            return Err(Error::Unsupported(
                "the pictures aren't on their own".into(),
            ));
        }
        let target = to.get().data[0].cast();
        let input_shape = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: texture.index,
                },
            },
        };
        let output_shape = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        // SAFETY: both textures are live ones of this device: `frame` keeps
        // the first, `to` the second. The views and the stream's reference to
        // one of them last until after the call that uses them, and the
        // reference is dropped here because the stream doesn't.
        unsafe {
            let missing = || Error::Failed(format!("couldn't {DOING}"));
            let from = ID3D11Texture2D::from_raw_borrowed(&texture.texture).ok_or_else(missing)?;
            let target = ID3D11Texture2D::from_raw_borrowed(&target).ok_or_else(missing)?;
            let (mut input, mut output) = (None, None);
            self.device
                .CreateVideoProcessorInputView(from, &self.shapes, &input_shape, Some(&mut input))
                .map_err(failed(DOING))?;
            self.device
                .CreateVideoProcessorOutputView(
                    target,
                    &self.shapes,
                    &output_shape,
                    Some(&mut output),
                )
                .map_err(failed(DOING))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: BOOL::from(true),
                pInputSurface: ManuallyDrop::new(input),
                ..Default::default()
            };
            let done = self.context.VideoProcessorBlt(
                &self.processor,
                output.as_ref(),
                0,
                std::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done.map_err(failed(DOING))?;
        }
        Ok(to)
    }

    pub fn frames(&self) -> &BufferRef {
        &self.frames
    }
}
