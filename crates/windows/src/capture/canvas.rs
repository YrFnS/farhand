//! Turns what Windows hands out into pictures that others may keep: the right
//! way up, with the pointer in them if it is wanted, on the graphics card or
//! in main memory.

use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Frame, GpuTexture, PixelFormat, Pixels, Plane};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
};
use windows::core::{Interface, Result};

use super::gpu::{Area, Drawing, Gpu};
use super::pointer_shape::Shape;
use super::pool::{Lent, Pool};
use super::turn::Turn;

pub struct Canvas {
    pub gpu: Gpu,
    picture: Option<Picture>,
    pointer: Option<Pointer>,
}

/// The screen as it last was, without the pointer: when only that moves, it
/// is drawn over this again.
struct Picture {
    size: (u32, u32),
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    target: ID3D11RenderTargetView,
    // What is lent has this picture's size.
    surfaces: Pool<Surface>,
    readable: Option<ID3D11Texture2D>,
    buffers: Pool<Vec<u8>>,
}

struct Surface {
    texture: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
}

struct Pointer {
    size: (u32, u32),
    over: ID3D11ShaderResourceView,
    flip: ID3D11ShaderResourceView,
}

impl Canvas {
    pub fn new(gpu: Gpu) -> Self {
        Self {
            gpu,
            picture: None,
            pointer: None,
        }
    }

    pub fn size(&self) -> Option<(u32, u32)> {
        self.picture.as_ref().map(|picture| picture.size)
    }

    /// Copies the screen as Windows hands it out, which it does only for a
    /// moment. `white` is the light of plain white on an HDR screen, and
    /// means nothing on another one.
    pub fn take(&mut self, screen: &ID3D11Texture2D, turn: Turn, white: f32) -> Result<()> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the pointer is to a live record, which the call fills.
        unsafe { screen.GetDesc(&raw mut about) };
        let size = turn.seen((about.Width, about.Height));
        let picture = match self.picture.take() {
            Some(picture) if picture.size == size => picture,
            _ => Picture::new(&self.gpu, size)?,
        };
        let picture = self.picture.insert(picture);
        if turn == Turn::None && about.Format == DXGI_FORMAT_B8G8R8A8_UNORM {
            self.gpu.copy(&picture.texture, screen);
        } else {
            let view = self.gpu.view(screen)?;
            let whole = Area {
                x: 0,
                y: 0,
                width: size.0,
                height: size.1,
            };
            let drawing = if about.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                Drawing::Dimmed(&view, white)
            } else {
                Drawing::Turned(&view)
            };
            self.gpu
                .draw(&drawing, turn.rows(size), whole, &picture.target);
        }
        Ok(())
    }

    pub fn set_pointer(&mut self, shape: &Shape) -> Result<()> {
        let size = (shape.width, shape.height);
        let view = |pixels| self.gpu.view(&self.gpu.filled(size, pixels)?);
        self.pointer = Some(Pointer {
            size,
            over: view(&shape.over)?,
            flip: view(&shape.flip)?,
        });
        Ok(())
    }

    /// The picture as it is now, with the pointer's top left corner at
    /// `pointer`. `None` before the first `take`.
    pub fn frame(
        &mut self,
        captured: Instant,
        pointer: Option<(i32, i32)>,
        memory_only: bool,
    ) -> Result<Option<Frame>> {
        let Some(picture) = &mut self.picture else {
            return Ok(None);
        };
        let gpu = &self.gpu;
        let pointed = pointer.zip(self.pointer.as_ref());
        let pixels = if memory_only && pointed.is_none() {
            picture.read(gpu, None)?
        } else {
            let surface = picture.surfaces.take(|| Surface::new(gpu, picture.size))?;
            gpu.copy(&surface.texture, &picture.texture);
            if let Some(((x, y), pointer)) = pointed {
                let area = Area {
                    x,
                    y,
                    width: pointer.size.0,
                    height: pointer.size.1,
                };
                let sources = [&picture.view, &pointer.over, &pointer.flip].map(Clone::clone);
                let corner = [[x, 0, 0, 0], [y, 0, 0, 0]];
                gpu.draw(&Drawing::Pointed(&sources), corner, area, &surface.target);
            }
            if memory_only {
                picture.read(gpu, Some(&surface.texture))?
            } else {
                lend(gpu, surface)
            }
        };
        Ok(Some(Frame {
            captured,
            width: picture.size.0,
            height: picture.size.1,
            pixels,
        }))
    }
}

impl Surface {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Result<Self> {
        let texture = gpu.texture(size)?;
        let target = gpu.target(&texture)?;
        Ok(Self { texture, target })
    }
}

fn lend(gpu: &Gpu, surface: Lent<Surface>) -> Pixels {
    Pixels::Texture(GpuTexture {
        device: gpu.device.as_raw(),
        texture: surface.texture.as_raw(),
        index: 0,
        format: PixelFormat::Bgrx,
        // Both pointers are good for as long as these two references.
        owner: Arc::new((surface, gpu.device.clone())),
    })
}

impl Picture {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Result<Self> {
        let texture = gpu.texture(size)?;
        Ok(Self {
            size,
            view: gpu.view(&texture)?,
            target: gpu.target(&texture)?,
            texture,
            surfaces: Pool::default(),
            readable: None,
            buffers: Pool::default(),
        })
    }

    /// Copies `texture`, or else this picture, to main memory. It waits for
    /// the card, which has everything before this to do first.
    fn read(&mut self, gpu: &Gpu, texture: Option<&ID3D11Texture2D>) -> Result<Pixels> {
        let readable = match &self.readable {
            Some(readable) => readable,
            None => self.readable.insert(gpu.readable(self.size)?),
        };
        gpu.copy(readable, texture.unwrap_or(&self.texture));
        let row = self.size.0 as usize * 4;
        let length = row * self.size.1 as usize;
        let mut buffer = self
            .buffers
            .take(|| Ok::<_, windows::core::Error>(vec![0; length]))?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the texture was made for reading. While it is mapped there
        // are `RowPitch` bytes, at least `row` of them pixels, for each of
        // its rows, and nothing writes to them.
        unsafe {
            gpu.context
                .Map(readable, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))?;
            let start = mapped.pData.cast::<u8>();
            for (y, to) in buffer.chunks_exact_mut(row).enumerate() {
                let from = start.add(y * mapped.RowPitch as usize);
                to.copy_from_slice(std::slice::from_raw_parts(from, row));
            }
            gpu.context.Unmap(readable, 0);
        }
        Ok(Pixels::Cpu(CpuPixels {
            format: PixelFormat::Bgrx,
            planes: vec![Plane {
                offset: 0,
                stride: row,
            }],
            bytes: Arc::new(buffer),
        }))
    }
}

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod tests;
