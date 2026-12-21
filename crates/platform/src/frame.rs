use std::any::Any;
use std::ffi::c_void;
use std::fmt;
use std::os::raw::c_int;
use std::sync::Arc;
use std::time::Instant;

/// One picture, on its way to an encoder or out of a decoder.
#[derive(Debug, Clone)]
pub struct Frame {
    /// When the system said the picture was ready.
    pub captured: Instant,
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
}

/// Where the pixels are. Main memory works everywhere and costs a copy; the
/// others stay on the graphics card.
#[derive(Debug, Clone)]
pub enum Pixels {
    Cpu(CpuPixels),
    /// Linux.
    DmaBuf(DmaBuf),
    /// Windows.
    Texture(GpuTexture),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Four bytes a pixel, blue first, the last one meaningless.
    Bgrx,
    /// Four bytes a pixel, red first, the last one meaningless.
    Rgbx,
    /// A full plane of brightness, then a half-size plane of colour pairs.
    /// BT.709, limited range.
    Nv12,
    /// A full plane of brightness, then two of colour, each half-size.
    /// BT.709, limited range.
    I420,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plane {
    pub offset: usize,
    /// Bytes from one row to the next.
    pub stride: usize,
}

#[derive(Clone)]
pub struct CpuPixels {
    pub format: PixelFormat,
    pub planes: Vec<Plane>,
    /// Shared, so a frame can be cloned without copying the picture. The
    /// owner gets its buffer back when the last clone is dropped.
    pub bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
}

impl fmt::Debug for CpuPixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CpuPixels")
            .field("format", &self.format)
            .field("planes", &self.planes)
            .field("bytes", &(*self.bytes).as_ref().len())
            .finish()
    }
}

/// A Linux graphics buffer.
#[derive(Clone)]
pub struct DmaBuf {
    /// A `DRM_FORMAT_` code.
    pub fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<DmaBufPlane>,
    /// Owns the descriptors in `planes` and closes them when it is dropped.
    pub owner: Arc<dyn Any + Send + Sync>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaBufPlane {
    pub fd: c_int,
    pub offset: u32,
    pub stride: u32,
}

impl fmt::Debug for DmaBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DmaBuf")
            .field("fourcc", &self.fourcc)
            .field("modifier", &self.modifier)
            .field("planes", &self.planes)
            .finish_non_exhaustive()
    }
}

/// A Direct3D 11 texture. The pointers are borrowed COM references that stay
/// good while `owner` lives; whoever keeps one longer adds its own reference.
/// The device has multithread protection on.
#[derive(Clone)]
pub struct GpuTexture {
    /// `ID3D11Device`
    pub device: *mut c_void,
    /// `ID3D11Texture2D`
    pub texture: *mut c_void,
    /// Which slice, when the texture is an array.
    pub index: u32,
    pub format: PixelFormat,
    pub owner: Arc<dyn Any + Send + Sync>,
}

// SAFETY: both pointers are to free-threaded COM objects that `owner`, itself
// Send and Sync, keeps alive, and the device has multithread protection on.
unsafe impl Send for GpuTexture {}
// SAFETY: as above; no method here gives out more than a copy of a pointer.
unsafe impl Sync for GpuTexture {}

impl fmt::Debug for GpuTexture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuTexture")
            .field("texture", &self.texture)
            .field("index", &self.index)
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}
