//! Pictures that stay on the graphics card, for its encoder.

use std::fs::{File, read_dir};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use farhand_platform::{DmaBuf, DmaBufPlane};
use gbm::{BufferObject, BufferObjectFlags, Device, Format, Modifier};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::{
    self as params, Flags, ZwpLinuxBufferParamsV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use super::feedback::{Feedback, ask};
use super::shot::GpuShape;
use super::{Desk, MOST_BUFFERS};
use crate::wire::{ANSWER, Link};

/// A buffer the desktop draws a picture into and an encoder reads from.
pub struct GpuBuffer {
    pub buffer: WlBuffer,
    fourcc: u32,
    modifier: u64,
    planes: Vec<DmaBufPlane>,
    /// What `planes` points to.
    _files: Vec<OwnedFd>,
    _object: BufferObject<()>,
    /// Freeing the object needs it, and an encoder may hold a picture for
    /// longer than the capture lives.
    _device: Device<Arc<File>>,
}

impl GpuBuffer {
    pub fn pixels(self: &Arc<Self>) -> DmaBuf {
        DmaBuf {
            fourcc: self.fourcc,
            modifier: self.modifier,
            planes: self.planes.clone(),
            owner: self.clone(),
        }
    }
}

impl Drop for GpuBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

/// Every failure here is an answer too: the capture goes through main memory
/// then.
pub struct GpuPool {
    dmabuf: ZwpLinuxDmabufV1,
    feedback: Feedback,
    device: Device<Arc<File>>,
    node: PathBuf,
    shape: Option<GpuShape>,
    buffers: Vec<Arc<GpuBuffer>>,
}

impl GpuPool {
    pub fn open(link: &mut Link<Desk>) -> Option<Self> {
        // Version 4 is the first that says which card the desktop draws on.
        let dmabuf: ZwpLinuxDmabufV1 = link.bind(4)?;
        let feedback = ask(link, &dmabuf)?;
        let node = render_node(Path::new("/sys/dev/char"), feedback.device)?;
        let file = File::options().read(true).write(true).open(&node).ok()?;
        Some(Self {
            dmabuf,
            feedback,
            device: Device::new(Arc::new(file)).ok()?,
            node,
            shape: None,
            buffers: Vec::new(),
        })
    }

    /// The card's device file. An encoder has to be on the same card.
    pub fn node(&self) -> &Path {
        &self.node
    }

    /// `Ok(None)` when all buffers are held, `Err` when this card can't.
    pub fn take(
        &mut self,
        link: &mut Link<Desk>,
        shape: GpuShape,
    ) -> Result<Option<Arc<GpuBuffer>>, ()> {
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
        let new = Arc::new(self.create(link, shape).ok_or(())?);
        self.buffers.push(new.clone());
        Ok(Some(new))
    }

    fn create(&self, link: &mut Link<Desk>, shape: GpuShape) -> Option<GpuBuffer> {
        let format = Format::try_from(shape.fourcc).ok()?;
        let object = self.allocate(shape, format)?;
        let modifier = u64::from(object.modifier());
        // An unlisted pair of format and modifier would end the connection.
        if !self.feedback.lists(shape.fourcc, modifier) {
            return None;
        }
        let mut files = Vec::new();
        let mut planes = Vec::new();
        for plane in 0..i32::try_from(object.plane_count()).ok()? {
            let file = object.fd_for_plane(plane).ok()?;
            planes.push(DmaBufPlane {
                fd: file.as_raw_fd(),
                offset: object.offset(plane),
                stride: object.stride_for_plane(plane),
            });
            files.push(file);
        }
        let buffer = self.import(link, shape, modifier, &files, &planes)?;
        Some(GpuBuffer {
            buffer,
            fourcc: shape.fourcc,
            modifier,
            planes,
            _files: files,
            _object: object,
            _device: self.device.clone(),
        })
    }

    fn allocate(&self, shape: GpuShape, format: Format) -> Option<BufferObject<()>> {
        let (width, height) = (shape.width, shape.height);
        if width == 0 || height == 0 {
            return None;
        }
        // Compressed layouts have more planes than colours, and few video
        // encoders read those.
        let plain = self
            .feedback
            .modifiers(shape.fourcc)
            .map(Modifier::from)
            .filter(|modifier| *modifier != Modifier::Invalid)
            .filter(|modifier| {
                self.device.format_modifier_plane_count(format, *modifier) == Some(1)
            });
        let usage = BufferObjectFlags::RENDERING;
        self.device
            .create_buffer_object_with_modifiers2(width, height, format, plain, usage)
            .or_else(|_| {
                self.device
                    .create_buffer_object(width, height, format, usage)
            })
            .ok()
    }

    fn import(
        &self,
        link: &mut Link<Desk>,
        shape: GpuShape,
        modifier: u64,
        files: &[OwnedFd],
        planes: &[DmaBufPlane],
    ) -> Option<WlBuffer> {
        let answer = Arc::new(Mutex::new(Answer::None));
        let handle = link.handle();
        let params = self.dmabuf.create_params(&handle, answer.clone());
        for (index, (file, plane)) in (0..).zip(files.iter().zip(planes)) {
            let (high, low) = ((modifier >> 32) as u32, modifier as u32);
            params.add(file.as_fd(), index, plane.offset, plane.stride, high, low);
        }
        let (width, height) = (shape.width.try_into().ok()?, shape.height.try_into().ok()?);
        params.create(width, height, shape.fourcc, Flags::empty());
        let answered = link.wait(Instant::now() + ANSWER, |_| {
            !matches!(
                *answer.lock().unwrap_or_else(PoisonError::into_inner),
                Answer::None
            )
        });
        params.destroy();
        let mut answer = answer.lock().unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *answer, Answer::Refused) {
            Answer::Made(buffer) if answered.is_ok() => Some(buffer),
            Answer::Made(_) | Answer::Refused | Answer::None => None,
        }
    }
}

/// The desktop's answer to a buffer it was given.
enum Answer {
    None,
    Made(WlBuffer),
    Refused,
}

impl Dispatch<ZwpLinuxBufferParamsV1, Arc<Mutex<Answer>>> for Desk {
    fn event(
        _: &mut Self,
        _: &ZwpLinuxBufferParamsV1,
        event: params::Event,
        answer: &Arc<Mutex<Answer>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut answer = answer.lock().unwrap_or_else(PoisonError::into_inner);
        *answer = match event {
            params::Event::Created { buffer } => Answer::Made(buffer),
            params::Event::Failed | _ => Answer::Refused,
        };
    }

    event_created_child!(Desk, ZwpLinuxBufferParamsV1, [
        params::EVT_CREATED_OPCODE => (WlBuffer, ()),
    ]);
}

/// The file programs open to use a card without being its master. The desktop
/// names the card by any of its device numbers.
fn render_node(devices: &Path, device: u64) -> Option<PathBuf> {
    let (major, minor) = (rustix::fs::major(device), rustix::fs::minor(device));
    let siblings = devices.join(format!("{major}:{minor}/device/drm"));
    read_dir(siblings)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .find(|name| name.starts_with("renderD"))
        .map(|name| Path::new("/dev/dri").join(name))
}

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;
