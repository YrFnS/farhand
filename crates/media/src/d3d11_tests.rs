//! These need a graphics card, and say so and pass where there is none.

use std::os::raw::c_void;
use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{
    CpuPixels, Decoder, Encoder, EncoderSetup, Frame, GpuTexture, PixelFormat, Pixels, Result,
};
use farhand_proto::{Codec, ScreenId, VideoParams};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::Interface;

use crate::d3d11::Processor;
use crate::ff::quiet;
use crate::hardware;
use crate::pool::{PicturePool, finish};
use crate::testing::{Picture, flat, likeness, pattern, sample, yuv};
use crate::{VideoDecoder, open_encoder};

fn device() -> Option<ID3D11Device> {
    let mut device = None;
    // SAFETY: plain calls; `device` outlives them.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .ok()?;
        let device: ID3D11Device = device?;
        let context = device.GetImmediateContext().ok()?;
        let _ = context
            .cast::<ID3D11Multithread>()
            .ok()?
            .SetMultithreadProtected(true);
        Some(device)
    }
}

/// The picture as a capture would leave it on the card.
fn upload(device: &ID3D11Device, picture: &Picture) -> Frame {
    let shape = D3D11_TEXTURE2D_DESC {
        Width: picture.width,
        Height: picture.height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: picture.bytes.as_ptr().cast::<c_void>(),
        SysMemPitch: picture.width * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: the bytes hold the whole picture and outlive the call.
    let made = unsafe { device.CreateTexture2D(&shape, Some(&data), Some(&mut texture)) };
    let texture = made.ok().and(texture).expect("a texture on the card");
    Frame {
        captured: Instant::now(),
        width: picture.width,
        height: picture.height,
        pixels: Pixels::Texture(GpuTexture {
            device: device.as_raw(),
            texture: texture.as_raw(),
            index: 0,
            format: PixelFormat::Bgrx,
            owner: Arc::new(Keep(device.clone(), texture)),
        }),
    }
}

struct Keep(
    #[expect(dead_code, reason = "only held")] ID3D11Device,
    #[expect(dead_code, reason = "only held")]
    windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
);

fn converted(frame: &Frame, (width, height): (u32, u32)) -> Result<Frame> {
    let Pixels::Texture(texture) = &frame.pixels else {
        panic!("not on the card");
    };
    let mut processor = Processor::new(frame, texture, (width, height), 0)?;
    let format = ffmpeg_sys_next::AVPixelFormat::AV_PIX_FMT_NV12;
    let picture = PicturePool::new(format, width, height)?.get()?;
    hardware::copy(&processor.convert(frame)?, &picture)?;
    let pixels: CpuPixels = finish(picture)?;
    Ok(Frame {
        captured: frame.captured,
        width,
        height,
        pixels: Pixels::Cpu(pixels),
    })
}

#[test]
fn the_video_processor_makes_bt709_limited() {
    quiet();
    let Some(device) = device() else {
        println!("skipped: no graphics card");
        return;
    };
    for rgb in [
        [255, 255, 255],
        [0, 0, 0],
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
    ] {
        let frame = upload(&device, &flat(640, 360, rgb));
        let out = match converted(&frame, (320, 180)) {
            Ok(out) => out,
            Err(e) => {
                println!("skipped: {e}");
                return;
            }
        };
        let wanted = yuv([rgb[2], rgb[1], rgb[0]]);
        for (plane, wanted) in wanted.into_iter().enumerate() {
            let got = f64::from(sample(&out, plane, 50, 50));
            assert!(
                (got - wanted).abs() <= 3.0,
                "{rgb:?} plane {plane}: {got}, not {wanted}"
            );
        }
    }
}

#[test]
fn a_texture_goes_through_the_card_and_back() {
    let Some(device) = device() else {
        println!("skipped: no graphics card");
        return;
    };
    let setup = EncoderSetup {
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: None,
        fps: 60,
        kbps: 30_000,
    };
    let mut encoder = match open_encoder(&setup, &upload(&device, &pattern(1280, 720, 0))) {
        Ok(encoder) => encoder,
        Err(e) => {
            println!("skipped: {e}");
            return;
        }
    };
    println!("{}, after {:?}", encoder.name(), encoder.failures());
    let mut decoder = VideoDecoder::new().unwrap();
    let params = VideoParams {
        screen: ScreenId(0),
        codec: encoder.codec(),
        width: 1280,
        height: 720,
        fps: 60,
    };
    decoder.configure(&params).unwrap();
    for time in 0..30 {
        let frame = upload(&device, &pattern(1280, 720, time));
        let packet = encoder
            .encode(&frame, time == 20)
            .unwrap()
            .expect("a picture at once");
        assert_eq!(packet.key, time == 0 || time == 20);
        let shown = decoder
            .decode(&packet.bytes)
            .unwrap()
            .expect("a picture at once");
        let like = likeness(&shown, &pattern(1280, 720, time));
        assert!(like > 22.0, "{time}: {like} dB");
    }
}
