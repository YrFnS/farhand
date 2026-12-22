//! Finding a graphics card and getting it ready.

use std::sync::Arc;

use winit::window::Window;

/// The card that can draw in this window, on the first system that has one.
pub fn choose(window: &Arc<Window>) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), String> {
    // For a test on a computer without a card.
    let cpu_too = std::env::var_os("FARHAND_GPU_ON_CPU").is_some();
    let mut why = String::from("none was found");
    for backends in [
        wgpu::Backends::VULKAN | wgpu::Backends::DX12,
        wgpu::Backends::GL,
    ] {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::empty(),
            ..wgpu::InstanceDescriptor::new_with_display_handle(Box::new(Arc::clone(window)))
        });
        let surface = match instance.create_surface(Arc::clone(window)) {
            Ok(surface) => surface,
            Err(error) => {
                why = error.to_string();
                continue;
            }
        };
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        };
        match pollster::block_on(instance.request_adapter(&options)) {
            // Slower than drawing it here without a card's detour.
            Ok(adapter) if adapter.get_info().device_type == wgpu::DeviceType::Cpu && !cpu_too => {
                why = format!("only {}", adapter.get_info().name);
            }
            Ok(adapter) => return Ok((surface, adapter)),
            Err(error) => why = error.to_string(),
        }
    }
    Err(why)
}

pub fn configuration(
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
) -> Result<wgpu::SurfaceConfiguration, String> {
    let can = surface.get_capabilities(adapter);
    // The pictures are already made for a screen: no conversion on top.
    let format = can
        .formats
        .iter()
        .copied()
        .find(|format| {
            matches!(
                format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            )
        })
        .or_else(|| can.formats.first().copied())
        .ok_or("it can't draw in a window")?;
    // The newest picture goes out with the next refresh, and nothing
    // waits behind it.
    let present_mode = if can.present_modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::Fifo
    };
    let mut config = surface
        .get_default_config(adapter, 1, 1)
        .ok_or("it can't draw in a window")?;
    config.format = format;
    config.present_mode = present_mode;
    config.desired_maximum_frame_latency = 1;
    Ok(config)
}

/// One that draws the picture and one that draws the overlay.
pub fn pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let shader = device.create_shader_module(wgpu::include_wgsl!("gpu.wgsl"));
    let pipeline = |vertex: &str, fragment: &str, blend: Option<wgpu::BlendState>| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let picture = pipeline("picture_corner", "picture", None);
    let overlay = pipeline(
        "layer_corner",
        "overlay",
        Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
    );
    (picture, overlay)
}
