//! The graphics card that the screen hangs on, and the little drawing that
//! farhand does with it.

use std::ffi::c_void;

use windows::Win32::Foundation::{E_POINTER, HMODULE};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_FLAG, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VIEWPORT, D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::core::{Error, Interface, PCSTR, s};

use super::turn::Row;

const SHADERS: &str = include_str!("shaders.hlsl");

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    lock: ID3D11Multithread,
    cover: ID3D11VertexShader,
    turned: ID3D11PixelShader,
    dimmed: ID3D11PixelShader,
    pointed: ID3D11PixelShader,
    place: ID3D11Buffer,
}

/// Where a drawing goes: a rectangle of the target, which may reach past its
/// edges.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What the shaders read, as `Place` in their text says it.
#[repr(C)]
struct Place {
    rows: [Row; 2],
    white: [f32; 4],
}

pub enum Drawing<'a> {
    /// The first texture, turned.
    Turned(&'a ID3D11ShaderResourceView),
    /// An HDR screen's light, turned, with the light that plain white has.
    Dimmed(&'a ID3D11ShaderResourceView, f32),
    /// The first texture under the pointer in the other two.
    Pointed(&'a [ID3D11ShaderResourceView; 3]),
}

type Windows<T> = windows::core::Result<T>;

impl Gpu {
    pub fn new(adapter: &IDXGIAdapter) -> Windows<Self> {
        let (device, context) = device(adapter)?;
        let lock: ID3D11Multithread = device.cast()?;
        // SAFETY: takes a flag. From here on the encoder may use the device
        // from another thread.
        _ = unsafe { lock.SetMultithreadProtected(true) };
        if let Ok(dxgi) = device.cast::<IDXGIDevice>() {
            // SAFETY: takes a number up to 7. A game that keeps the card busy
            // shouldn't hold the picture up. It works without, so a refusal
            // doesn't matter.
            _ = unsafe { dxgi.SetGPUThreadPriority(7) };
        }
        let (cover, turned, dimmed, pointed) = (
            compile(s!("cover"), s!("vs_4_0"))?,
            compile(s!("turned"), s!("ps_4_0"))?,
            compile(s!("dimmed"), s!("ps_4_0"))?,
            compile(s!("pointed"), s!("ps_4_0"))?,
        );
        let size = size_of::<Place>() as u32;
        let description = D3D11_BUFFER_DESC {
            ByteWidth: size,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..D3D11_BUFFER_DESC::default()
        };
        // SAFETY: the code is what the compiler above made for these stages,
        // and the description says all there is about the buffer.
        unsafe {
            Ok(Self {
                cover: made(|to| device.CreateVertexShader(bytes(&cover), None, Some(to)))?,
                turned: made(|to| device.CreatePixelShader(bytes(&turned), None, Some(to)))?,
                dimmed: made(|to| device.CreatePixelShader(bytes(&dimmed), None, Some(to)))?,
                pointed: made(|to| device.CreatePixelShader(bytes(&pointed), None, Some(to)))?,
                place: made(|to| device.CreateBuffer(&raw const description, None, Some(to)))?,
                device,
                context,
                lock,
            })
        }
    }

    /// A texture on the card that drawings can go to and come from, which is
    /// also what hardware encoders ask of their input.
    pub fn texture(&self, size: (u32, u32)) -> Windows<ID3D11Texture2D> {
        self.make_texture(size, None)
    }

    /// One that holds `pixels` from the start: four bytes each, no gaps.
    pub fn filled(&self, size: (u32, u32), pixels: &[u8]) -> Windows<ID3D11Texture2D> {
        assert!(pixels.len() >= size.0 as usize * size.1 as usize * 4);
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: size.0 * 4,
            SysMemSlicePitch: 0,
        };
        self.make_texture(size, Some(&raw const data))
    }

    /// `data`, if any, must point to pixels enough for `size`.
    fn make_texture(
        &self,
        size: (u32, u32),
        data: Option<*const D3D11_SUBRESOURCE_DATA>,
    ) -> Windows<ID3D11Texture2D> {
        let uses = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        let description = describe(size, uses);
        // SAFETY: both callers, just above, keep to the condition on `data`.
        made(|to| unsafe {
            self.device
                .CreateTexture2D(&raw const description, data, Some(to))
        })
    }

    /// A texture in main memory, to copy one into and read it.
    pub fn readable(&self, size: (u32, u32)) -> Windows<ID3D11Texture2D> {
        let description = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..describe(size, D3D11_BIND_FLAG(0))
        };
        // SAFETY: the description is whole and outlives the call.
        made(|to| unsafe {
            self.device
                .CreateTexture2D(&raw const description, None, Some(to))
        })
    }

    pub fn view(&self, texture: &ID3D11Texture2D) -> Windows<ID3D11ShaderResourceView> {
        // SAFETY: without a description it is a view of the whole texture.
        made(|to| unsafe {
            self.device
                .CreateShaderResourceView(texture, None, Some(to))
        })
    }

    pub fn target(&self, texture: &ID3D11Texture2D) -> Windows<ID3D11RenderTargetView> {
        // SAFETY: as above.
        made(|to| unsafe { self.device.CreateRenderTargetView(texture, None, Some(to)) })
    }

    pub fn copy(&self, to: &ID3D11Texture2D, from: &ID3D11Texture2D) {
        // SAFETY: both are of this device, and callers pass two of the same
        // size and format. The card does it later, but in order.
        unsafe { self.context.CopyResource(to, from) };
    }

    pub fn draw(&self, drawing: &Drawing, rows: [Row; 2], area: Area, to: &ID3D11RenderTargetView) {
        let _turn = self.hold();
        let (shader, sources) = match drawing {
            Drawing::Turned(view) => (&self.turned, vec![Some((*view).clone())]),
            Drawing::Dimmed(view, _) => (&self.dimmed, vec![Some((*view).clone())]),
            Drawing::Pointed(views) => (&self.pointed, views.iter().cloned().map(Some).collect()),
        };
        let white = match drawing {
            Drawing::Dimmed(_, white) => *white,
            Drawing::Turned(_) | Drawing::Pointed(_) => 1.0,
        };
        let place = Place {
            rows,
            white: [white; 4],
        };
        let viewport = D3D11_VIEWPORT {
            TopLeftX: area.x as f32,
            TopLeftY: area.y as f32,
            Width: area.width as f32,
            Height: area.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let nothing: [Option<ID3D11ShaderResourceView>; 3] = [None, None, None];
        // SAFETY: everything belongs to this device, and `place` is as large
        // as the buffer. Every setting the drawing depends on is set, since
        // the encoder uses the same context and leaves its own behind.
        unsafe {
            let context = &self.context;
            let numbers = (&raw const place).cast::<c_void>();
            context.UpdateSubresource(&self.place, 0, None, numbers, 0, 0);
            context.IASetInputLayout(None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.cover, None);
            context.GSSetShader(None, None);
            context.RSSetState(None);
            context.RSSetViewports(Some(&[viewport]));
            context.PSSetShader(shader, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.place.clone())]));
            context.OMSetBlendState(None, None, u32::MAX);
            context.OMSetDepthStencilState(None, 0);
            context.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            context.PSSetShaderResources(0, Some(&sources));
            context.Draw(3, 0);
            // A texture that is still set as a source can't become a target.
            context.PSSetShaderResources(0, Some(&nothing));
            context.OMSetRenderTargets(None, None);
        }
    }

    /// Keeps the encoder's thread out while several calls belong together.
    fn hold(&self) -> Held<'_> {
        // SAFETY: takes nothing. `Held` undoes it.
        unsafe { self.lock.Enter() };
        Held(&self.lock)
    }
}

struct Held<'a>(&'a ID3D11Multithread);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        // SAFETY: undoes the `Enter` that came with it, on the same thread.
        unsafe { self.0.Leave() };
    }
}

/// Direct3D gives a new object through a pointer. `make` gets that pointer.
fn made<T>(make: impl FnOnce(*mut Option<T>) -> Windows<()>) -> Windows<T> {
    let mut object = None;
    make(&raw mut object)?;
    // It never says yes and gives nothing.
    object.ok_or_else(|| E_POINTER.into())
}

fn describe(size: (u32, u32), uses: D3D11_BIND_FLAG) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: uses.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn device(adapter: &IDXGIAdapter) -> Windows<(ID3D11Device, ID3D11DeviceContext)> {
    let make = |flags| {
        let levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let mut context = None;
        // SAFETY: with an adapter given the kind of driver must be "unknown".
        // Both pointers are to live places for one object each.
        let device = made(|to| unsafe {
            D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(to),
                None,
                Some(&raw mut context),
            )
        })?;
        Ok((device, context.ok_or_else(|| Error::from(E_POINTER))?))
    };
    // The encoder wants the video part. Cards without one, as in virtual
    // machines, can still show a picture.
    let bgra = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    make(bgra | D3D11_CREATE_DEVICE_VIDEO_SUPPORT).or_else(|_| make(bgra))
}

fn compile(entry: PCSTR, target: PCSTR) -> Windows<ID3DBlob> {
    // SAFETY: the pointer and the length are those of the shaders' text, and
    // both names end with a zero.
    made(|to| unsafe {
        D3DCompile(
            SHADERS.as_ptr().cast(),
            SHADERS.len(),
            s!("shaders.hlsl"),
            None,
            None,
            entry,
            target,
            0,
            0,
            to,
            None,
        )
    })
}

fn bytes(code: &ID3DBlob) -> &[u8] {
    // SAFETY: the pointer and the size are the blob's own, which nobody
    // writes to and which lives as long as the slice.
    unsafe {
        let start = code.GetBufferPointer().cast::<u8>();
        std::slice::from_raw_parts(start, code.GetBufferSize())
    }
}
