//! The two ways a picture can come: on the graphics card or through memory.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Error, Frame, Pixels, Plane, Result};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::Transform;

use super::gpu::{GpuBuffer, GpuPool};
use super::memory::{MemoryPool, Shared};
use super::shot::Notes;
use super::turn::{Colours, colours, finish, is_finished};
use super::{Desk, MOST_BUFFERS};
use crate::outputs::OutputInfo;
use crate::wire::Link;

pub enum Buffer {
    /// For a question that failed before it needed one.
    None,
    Memory(Arc<Shared>),
    Gpu(Arc<GpuBuffer>),
}

impl Buffer {
    pub fn proxy(&self) -> Option<&WlBuffer> {
        match self {
            Self::None => None,
            Self::Memory(shared) => Some(&shared.buffer),
            Self::Gpu(gpu) => Some(&gpu.buffer),
        }
    }
}

pub struct Route {
    gpu: Option<GpuPool>,
    memory: MemoryPool,
    /// Pictures that were turned or recoloured.
    finished: Vec<Arc<Vec<u8>>>,
    /// The desktop turns the picture of a rotated screen itself.
    upright: bool,
}

impl Route {
    pub fn open(link: &mut Link<Desk>, memory_only: bool, upright: bool) -> Result<Self> {
        Ok(Self {
            gpu: (!memory_only).then(|| GpuPool::open(link)).flatten(),
            memory: MemoryPool::open(link)?,
            finished: Vec::new(),
            upright,
        })
    }

    pub fn node(&self) -> Option<&Path> {
        self.gpu.as_ref().map(GpuPool::node)
    }

    /// `None` when every buffer is still held.
    pub fn take(&mut self, link: &mut Link<Desk>, notes: &Notes) -> Result<Option<Buffer>> {
        if let (Some(pool), Some(shape)) = (&mut self.gpu, notes.gpu) {
            match pool.take(link, shape) {
                Ok(buffer) => return Ok(buffer.map(Buffer::Gpu)),
                // This card can't. Memory always works.
                Err(()) => self.gpu = None,
            }
        }
        let shape = notes.memory.ok_or_else(|| {
            Error::Unsupported("The desktop's pictures are in a form farhand can't read.".into())
        })?;
        Ok(self.memory.take(link, shape)?.map(Buffer::Memory))
    }

    /// `None` when the picture has to be taken once more, the other way.
    pub fn finish(
        &mut self,
        buffer: Buffer,
        notes: &Notes,
        info: &OutputInfo,
        captured: Instant,
    ) -> Result<Option<Frame>> {
        let unreadable = || Error::Failed("The desktop's picture makes no sense.".into());
        match buffer {
            Buffer::None => Ok(None),
            Buffer::Gpu(gpu) => {
                let shape = notes.gpu.ok_or_else(unreadable)?;
                let turn = turn(info, (shape.width, shape.height), self.upright);
                if turn != Transform::Normal || notes.upside_down {
                    // Encoders can't turn it, so memory does from here on.
                    self.gpu = None;
                    return Ok(None);
                }
                Ok(Some(Frame {
                    captured,
                    width: shape.width,
                    height: shape.height,
                    pixels: Pixels::DmaBuf(gpu.pixels()),
                }))
            }
            Buffer::Memory(shared) => {
                let shape = notes.memory.ok_or_else(unreadable)?;
                let turn = turn(info, (shape.width, shape.height), self.upright);
                let (size, pixels) = match colours(shape.format) {
                    Some(Colours::Ready(format))
                        if is_finished(&shape, turn, notes.upside_down) =>
                    {
                        let plane = Plane {
                            offset: 0,
                            stride: shape.stride as usize,
                        };
                        let pixels = CpuPixels {
                            format,
                            planes: vec![plane],
                            bytes: shared,
                        };
                        ((shape.width, shape.height), pixels)
                    }
                    Some(_) | None => {
                        let mut out = self.spare();
                        let room = Arc::get_mut(&mut out).ok_or_else(unreadable)?;
                        let from = (*shared).as_ref();
                        let (size, format) = finish(from, &shape, turn, notes.upside_down, room)
                            .ok_or_else(unreadable)?;
                        if self.finished.len() < MOST_BUFFERS {
                            self.finished.push(out.clone());
                        }
                        let plane = Plane {
                            offset: 0,
                            stride: size.0 as usize * 4,
                        };
                        let pixels = CpuPixels {
                            format,
                            planes: vec![plane],
                            bytes: out,
                        };
                        (size, pixels)
                    }
                };
                Ok(Some(Frame {
                    captured,
                    width: size.0,
                    height: size.1,
                    pixels: Pixels::Cpu(pixels),
                }))
            }
        }
    }

    /// A finished picture's memory that nobody reads any more. It leaves the
    /// pool until it is filled again.
    fn spare(&mut self) -> Arc<Vec<u8>> {
        let free = self
            .finished
            .iter_mut()
            .position(|old| Arc::get_mut(old).is_some());
        free.map_or_else(Default::default, |at| self.finished.swap_remove(at))
    }
}

/// What is left to do to a picture of `given` size until it is upright.
/// `upright` says that the desktop turns pictures itself.
fn turn(info: &OutputInfo, given: (u32, u32), upright: bool) -> Transform {
    // Where the shape of the picture shows it, that counts most.
    let square = info.mode.0 == info.mode.1;
    let done = if info.is_sideways() && !square {
        given == info.size()
    } else {
        upright
    };
    if done {
        Transform::Normal
    } else {
        info.transform
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
