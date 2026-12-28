//! Windows' Desktop Duplication: a copy of one screen, handed out each time
//! something on it changed.

use std::time::Duration;

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_NOT_FOUND, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_INFO, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME,
    IDXGIAdapter, IDXGIDevice, IDXGIFactory1, IDXGIOutput, IDXGIOutput1, IDXGIOutput5,
    IDXGIOutputDuplication,
};
use windows::core::{Interface, Result};

use super::gpu::Gpu;
use super::light::{Light, is_hdr};
use super::pointer_shape::{Kind, Shape};
use super::turn::Turn;
use crate::monitor_names::text;

/// The graphics card that drives a screen, and the screen as that card sees
/// it. `name` is like `\\.\DISPLAY1`.
pub fn find(name: &str) -> Result<(IDXGIAdapter, IDXGIOutput)> {
    // A factory knows only the screens there were when it was made, so each
    // search makes a new one.
    // SAFETY: takes nothing.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    for index in 0.. {
        // SAFETY: takes a number. Past the last card it says "not found",
        // which ends the search.
        let adapter: IDXGIAdapter = unsafe { factory.EnumAdapters1(index) }?.cast()?;
        if let Some(output) = output(&adapter, name)? {
            return Ok((adapter, output));
        }
    }
    Err(DXGI_ERROR_NOT_FOUND.into())
}

fn output(adapter: &IDXGIAdapter, name: &str) -> Result<Option<IDXGIOutput>> {
    for index in 0.. {
        // SAFETY: takes a number.
        let output = match unsafe { adapter.EnumOutputs(index) } {
            Ok(output) => output,
            Err(why) if why.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(why) => return Err(why),
        };
        // SAFETY: takes nothing and gives a record by value.
        if text(&unsafe { output.GetDesc() }?.DeviceName) == name {
            return Ok(Some(output));
        }
    }
    Ok(None)
}

pub struct Duplication {
    duplication: IDXGIOutputDuplication,
    pub turn: Turn,
    /// For a screen that is HDR.
    light: Option<Light>,
    /// Whether the last picture still has to be given back.
    held: bool,
}

/// One change. Good until the next `next`.
pub struct Update {
    pub about: DXGI_OUTDUPL_FRAME_INFO,
    pub screen: ID3D11Texture2D,
}

impl Duplication {
    /// The screen must hang on the card that `gpu` is.
    pub fn open(gpu: &Gpu, name: &str) -> Result<Self> {
        let fresh = find(name);
        let hdr = fresh.as_ref().is_ok_and(|(_, output)| is_hdr(output));
        let light = hdr.then(|| Light::of(name));
        let formats = if hdr { HDR } else { PLAIN };
        // The way from the device itself always leads to the same card. If
        // its list is too old to have the screen, a new one may.
        let known = || -> Result<Option<IDXGIOutput>> {
            // SAFETY: takes nothing.
            output(
                &unsafe { gpu.device.cast::<IDXGIDevice>()?.GetAdapter() }?,
                name,
            )
        };
        if let Ok(Some(output)) = known()
            && let Ok(duplication) = duplicate(&output, &gpu.device, formats)
        {
            return Ok(Self::new(duplication, light));
        }
        let (_, output) = fresh?;
        let duplication = duplicate(&output, &gpu.device, formats)?;
        Ok(Self::new(duplication, light))
    }

    pub fn new(duplication: IDXGIOutputDuplication, light: Option<Light>) -> Self {
        // SAFETY: takes nothing and gives a record by value.
        let rotation = unsafe { duplication.GetDesc() }.Rotation;
        Self {
            duplication,
            turn: match rotation {
                DXGI_MODE_ROTATION_ROTATE90 => Turn::Quarter,
                DXGI_MODE_ROTATION_ROTATE180 => Turn::Half,
                DXGI_MODE_ROTATION_ROTATE270 => Turn::ThreeQuarters,
                // Not turned, or not said.
                _ => Turn::None,
            },
            light,
            held: false,
        }
    }

    /// The light of plain white on this screen, if it is an HDR one.
    pub fn white(&mut self) -> f32 {
        self.light.as_mut().map_or(1.0, Light::white)
    }

    /// Everything that changed since the last one, in one picture, or `None`
    /// when nothing did for `wait`.
    ///
    /// The picture is given back only here, just before the next is asked
    /// for: Microsoft advises it, because Windows then keeps note of changes
    /// meanwhile instead of drawing every one of them into the copy.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Update>> {
        if std::mem::take(&mut self.held) {
            // SAFETY: takes nothing, and there is a picture to give back.
            unsafe { self.duplication.ReleaseFrame() }?;
        }
        // Rounded up, or a wait below a millisecond would spin.
        let millis = u32::try_from(wait.as_nanos().div_ceil(1_000_000)).unwrap_or(60_000);
        let mut about = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut screen = None;
        // SAFETY: both pointers are to live places of the right kind, and no
        // picture is held.
        let got = unsafe {
            self.duplication
                .AcquireNextFrame(millis, &raw mut about, &raw mut screen)
        };
        match got {
            Ok(()) => self.held = true,
            Err(why) if why.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
            Err(why) => return Err(why),
        }
        let screen = screen.map(|screen| screen.cast()).transpose()?;
        Ok(screen.map(|screen| Update { about, screen }))
    }

    /// The pointer's new look. `None` if it is of a kind nobody knows.
    pub fn pointer(&self, about: &DXGI_OUTDUPL_FRAME_INFO) -> Result<Option<Shape>> {
        let mut bytes = vec![0_u8; about.PointerShapeBufferSize as usize];
        let mut used = 0;
        let mut info = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
        // SAFETY: the buffer is as large as the call is told, and the others
        // are live places of the right kind. A picture is held.
        unsafe {
            self.duplication.GetFramePointerShape(
                about.PointerShapeBufferSize,
                bytes.as_mut_ptr().cast(),
                &raw mut used,
                &raw mut info,
            )
        }?;
        let kinds = [
            (DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME, Kind::Monochrome),
            (DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, Kind::Colour),
            (
                DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR,
                Kind::MaskedColour,
            ),
        ];
        let kind = kinds
            .iter()
            .find(|(number, _)| number.0 as u32 == info.Type);
        Ok(kind
            .and_then(|(_, kind)| Shape::read(*kind, info.Width, info.Height, info.Pitch, &bytes)))
    }
}

/// Eight bits a colour, whatever the screen runs at.
const PLAIN: &[DXGI_FORMAT] = &[DXGI_FORMAT_B8G8R8A8_UNORM];
/// From an HDR screen the light itself. Windows' own way to eight bits takes
/// 80 candela for white and cuts off what is brighter, which on such a screen
/// is most of what there is. A game that fills it may still have eight bits.
const HDR: &[DXGI_FORMAT] = &[DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];

fn duplicate(
    output: &IDXGIOutput,
    device: &ID3D11Device,
    formats: &[DXGI_FORMAT],
) -> Result<IDXGIOutputDuplication> {
    if let Ok(output) = output.cast::<IDXGIOutput5>() {
        // SAFETY: the device is alive, and the flags must be 0.
        let new = unsafe { output.DuplicateOutput1(device, 0, formats) };
        if new.is_ok() {
            return new;
        }
    }
    // The older call always gives eight bits, and doesn't mind a process that
    // isn't aware of real pixels.
    // SAFETY: the device is alive.
    unsafe { output.cast::<IDXGIOutput1>()?.DuplicateOutput(device) }
}
