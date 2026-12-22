//! Pictures through main memory, for encoders without a graphics card.

use std::fs::File;
use std::os::fd::AsFd;
use std::sync::Arc;

use farhand_platform::{Error, Result};
use memmap2::{MmapOptions, MmapRaw};
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, ftruncate, memfd_create};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::WlShm;

use super::turn::{Shape, colours};
use super::{Desk, MOST_BUFFERS};
use crate::wire::{Link, lacking};

/// Memory that the desktop writes a picture into.
pub struct Shared {
    pub buffer: WlBuffer,
    map: MmapRaw,
}

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: the map lives as long as `self` and its file can't shrink.
        // The desktop writes to it only between a request to copy and the
        // answer, and `MemoryPool::take` gives a buffer out for that only
        // when nobody else holds it, so nobody reads it then.
        unsafe { std::slice::from_raw_parts(self.map.as_ptr(), self.map.len()) }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

pub struct MemoryPool {
    shm: WlShm,
    shape: Option<Shape>,
    buffers: Vec<Arc<Shared>>,
}

impl MemoryPool {
    pub fn open(link: &Link<Desk>) -> Result<Self> {
        Ok(Self {
            shm: link.bind(1).ok_or_else(|| lacking("see the screen"))?,
            shape: None,
            buffers: Vec::new(),
        })
    }

    /// A buffer nobody holds, or `None` when all are held.
    pub fn take(&mut self, link: &Link<Desk>, shape: Shape) -> Result<Option<Arc<Shared>>> {
        if self.shape != Some(shape) {
            self.buffers.clear();
            self.shape = Some(shape);
        }
        // `get_mut` also makes sure that a reader on another thread is done.
        if let Some(free) = self
            .buffers
            .iter_mut()
            .find_map(|buffer| Arc::get_mut(buffer).is_some().then_some(buffer))
        {
            return Ok(Some(free.clone()));
        }
        if self.buffers.len() >= MOST_BUFFERS {
            return Ok(None);
        }
        let new = Arc::new(self.create(link, shape)?);
        self.buffers.push(new.clone());
        Ok(Some(new))
    }

    fn create(&self, link: &Link<Desk>, shape: Shape) -> Result<Shared> {
        if colours(shape.format).is_none() || !shape.is_sound() {
            return Err(Error::Unsupported(format!(
                "This screen hands out pictures farhand can't read ({:?}). Set it to 8 or 10 bits \
                 a colour in Hyprland's monitor settings.",
                shape.format
            )));
        }
        let failed = |e: std::io::Error| {
            Error::Failed(format!("There is no memory for the screen's picture: {e}."))
        };
        let file = File::from(
            memfd_create(
                "farhand-screen",
                MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
            )
            .map_err(|e| failed(e.into()))?,
        );
        let size = shape.bytes();
        ftruncate(&file, size as u64).map_err(|e| failed(e.into()))?;
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::SEAL)
            .map_err(|e| failed(e.into()))?;
        let map = MmapOptions::new()
            .len(size)
            .map_raw(&file)
            .map_err(failed)?;
        let (width, height, stride) =
            (shape.width as i32, shape.height as i32, shape.stride as i32);
        let handle = link.handle();
        // `is_sound` keeps all of these far below what an i32 holds.
        let pool = self.shm.create_pool(file.as_fd(), size as i32, &handle, ());
        let buffer = pool.create_buffer(0, width, height, stride, shape.format, &handle, ());
        pool.destroy();
        Ok(Shared { buffer, map })
    }
}
