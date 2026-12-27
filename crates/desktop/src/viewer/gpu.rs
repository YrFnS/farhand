//! Draws on Vulkan, Direct3D 12 or OpenGL. Pictures go to the graphics card
//! as they left the decoder, and a shader makes colours of them.

use std::sync::{Arc, Mutex, PoisonError};

use farhand_platform::{Frame, PixelFormat};
use winit::window::Window;

use super::gpu_start::{choose, configuration, pipelines};
use super::paint::{Layer, Place};
use super::planes::planes;
use crate::lang::tr;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Look {
    at: [f32; 4],
    step: [f32; 2],
    split: f32,
    unused: f32,
}

/// One size and kind of picture on the card.
struct Picture {
    size: (u32, u32),
    format: PixelFormat,
    planes: [wgpu::Texture; 3],
    group: wgpu::BindGroup,
}

struct Overlay {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

pub struct Gpu {
    pub name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    configured: bool,
    draw_picture: wgpu::RenderPipeline,
    draw_overlay: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    look: wgpu::Buffer,
    picture: Option<Picture>,
    overlay: Option<Overlay>,
    lost: Arc<Mutex<Option<String>>>,
}

/// Keeps the first, which is the cause of the rest.
fn note(lost: &Mutex<Option<String>>, why: String) {
    lost.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert(why);
}

fn trouble(lost: &Mutex<Option<String>>) -> Option<String> {
    lost.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

impl Gpu {
    /// On the window's thread. After that it works on any one thread.
    pub fn new(window: &Arc<Window>) -> Result<Self, String> {
        let (surface, adapter) = choose(window)?;
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        let lost = Arc::new(Mutex::new(None));
        device.set_device_lost_callback({
            let lost = Arc::clone(&lost);
            move |_, why| note(&lost, why)
        });
        // Without this an error in a driver would end the whole app.
        device.on_uncaptured_error({
            let lost = Arc::clone(&lost);
            Arc::new(move |error| note(&lost, error.to_string()))
        });

        let config = configuration(&surface, &adapter)?;
        let (draw_picture, draw_overlay) = pipelines(&device, config.format);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let look = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<Look>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let info = adapter.get_info();
        if let Some(why) = trouble(&lost) {
            return Err(format!("{}: {why}", info.name));
        }
        Ok(Self {
            name: format!(
                "{} ({:?}, {:?})",
                info.name, info.backend, config.present_mode
            ),
            device,
            queue,
            surface,
            config,
            configured: false,
            draw_picture,
            draw_overlay,
            sampler,
            look,
            picture: None,
            overlay: None,
            lost,
        })
    }

    pub fn blank(&mut self) {
        self.picture = None;
    }

    fn texture(&self, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    fn new_picture(&self, size: (u32, u32), format: PixelFormat) -> Picture {
        let half = (size.0.div_ceil(2), size.1.div_ceil(2));
        let one = wgpu::TextureFormat::R8Unorm;
        let split = format == PixelFormat::I420;
        let planes = if split {
            [size, half, half].map(|size| self.texture(size, one))
        } else {
            [
                self.texture(size, one),
                self.texture(half, wgpu::TextureFormat::Rg8Unorm),
                self.texture((1, 1), one),
            ]
        };
        let views = planes
            .each_ref()
            .map(|plane| plane.create_view(&Default::default()));
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.draw_picture.get_bind_group_layout(0),
            entries: &[
                entry(0, self.look.as_entire_binding()),
                entry(1, wgpu::BindingResource::Sampler(&self.sampler)),
                entry(2, wgpu::BindingResource::TextureView(&views[0])),
                entry(3, wgpu::BindingResource::TextureView(&views[1])),
                entry(4, wgpu::BindingResource::TextureView(&views[2])),
            ],
        });
        Picture {
            size,
            format,
            planes,
            group,
        }
    }

    fn upload(&mut self, frame: &Frame) -> Result<(), String> {
        let (format, rows) = planes(frame)?;
        let size = (frame.width, frame.height);
        let largest = self.device.limits().max_texture_dimension_2d;
        if size.0 > largest || size.1 > largest {
            return Err(tr!(
                "The picture is larger than this graphics card can show ({largest}).",
                largest = largest
            ));
        }
        let picture = match self.picture.take() {
            Some(old) if old.size == size && old.format == format => old,
            Some(_) | None => self.new_picture(size, format),
        };
        for (texture, plane) in picture.planes.iter().zip(rows) {
            self.queue.write_texture(
                texture.as_image_copy(),
                plane.bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: u32::try_from(plane.stride).ok(),
                    rows_per_image: None,
                },
                texture.size(),
            );
        }
        self.picture = Some(picture);
        Ok(())
    }

    fn upload_layer(&mut self, layer: &Mutex<Layer>) {
        let mut layer = layer.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(mut area) = layer.changed.take() else {
            return;
        };
        let (width, height) = layer.size;
        let overlay = match self.overlay.take() {
            Some(old) if (old.texture.width(), old.texture.height()) == layer.size => old,
            Some(_) | None => {
                area = [0, 0, width, height];
                let texture = self.texture(layer.size, wgpu::TextureFormat::Rgba8Unorm);
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.draw_overlay.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    }],
                });
                Overlay { texture, group }
            }
        };
        let [left, top, right, bottom] = area;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: left,
                    y: top,
                    z: 0,
                },
                ..overlay.texture.as_image_copy()
            },
            &layer.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: u64::from(top) * u64::from(width) * 4 + u64::from(left) * 4,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: right.min(width) - left,
                height: bottom.min(height) - top,
                depth_or_array_layers: 1,
            },
        );
        self.overlay = Some(overlay);
    }

    /// The window's next image, or `None` while nobody could see it.
    fn target(&mut self, window: (u32, u32)) -> Option<wgpu::SurfaceTexture> {
        let largest = self.device.limits().max_texture_dimension_2d;
        let size = (window.0.min(largest), window.1.min(largest));
        if !self.configured || (self.config.width, self.config.height) != size {
            (self.config.width, self.config.height) = size;
            self.surface.configure(&self.device, &self.config);
            self.configured = true;
        }
        for _ in 0..2 {
            match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture) => return Some(texture),
                // Good enough to draw on. The next one fits.
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.configured = false;
                    return Some(texture);
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.surface.configure(&self.device, &self.config);
                }
                wgpu::CurrentSurfaceTexture::Timeout
                | wgpu::CurrentSurfaceTexture::Occluded
                | wgpu::CurrentSurfaceTexture::Validation => return None,
            }
        }
        None
    }

    fn look(&self, place: Place, picture: &Picture) -> Look {
        let (w, h) = (place.window.0 as f32, place.window.1 as f32);
        let at = place.picture;
        Look {
            at: [
                at.x / w * 2.0 - 1.0,
                1.0 - at.y / h * 2.0,
                at.w / w * 2.0,
                at.h / h * 2.0,
            ],
            // Nothing to smooth when it is drawn at its size or larger.
            step: [
                if at.w < picture.size.0 as f32 {
                    1.0 / at.w
                } else {
                    0.0
                },
                if at.h < picture.size.1 as f32 {
                    1.0 / at.h
                } else {
                    0.0
                },
            ],
            split: f32::from(u8::from(picture.format == PixelFormat::I420)),
            unused: 0.0,
        }
    }

    /// Whether it reached the window.
    pub fn draw(
        &mut self,
        frame: Option<&Frame>,
        place: Place,
        layer: &Mutex<Layer>,
    ) -> Result<bool, String> {
        if let Some(why) = trouble(&self.lost) {
            return Err(why);
        }
        if let Some(frame) = frame {
            self.upload(frame)?;
        }
        self.upload_layer(layer);
        let Some(target) = self.target(place.window) else {
            return Ok(false);
        };
        if let Some(picture) = &self.picture {
            let look = self.look(place, picture);
            self.queue
                .write_buffer(&self.look, 0, bytemuck::bytes_of(&look));
        }
        let view = target.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if let Some(picture) = &self.picture {
                pass.set_pipeline(&self.draw_picture);
                pass.set_bind_group(0, &picture.group, &[]);
                pass.draw(0..4, 0..1);
            }
            if let Some(overlay) = &self.overlay {
                pass.set_pipeline(&self.draw_overlay);
                pass.set_bind_group(0, &overlay.group, &[]);
                pass.draw(0..4, 0..1);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(target);
        Ok(true)
    }
}
