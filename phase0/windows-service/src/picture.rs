//! A picture of the first screen, as plain pixels, and what can be said of it
//! without looking.

use std::io::Write;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter,
    IDXGIFactory1, IDXGIOutput1,
};
use windows::core::{Error, Interface, Result};

/// For Windows to let the screen be copied.
const PATIENCE: Duration = Duration::from_secs(4);
/// For a picture, once it does.
const WAIT: Duration = Duration::from_secs(1);

pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Blue, green, red and nothing, without gaps.
    pub bytes: Vec<u8>,
}

/// The screen at the desktop's corner. Call it on a thread that is on the
/// desktop in front. While Windows changes desktops it refuses for a moment,
/// so one refusal is no answer yet.
pub fn take() -> Result<Picture> {
    let start = Instant::now();
    loop {
        match once() {
            Err(_) if start.elapsed() < PATIENCE => sleep(Duration::from_millis(200)),
            answer => return answer,
        }
    }
}

fn once() -> Result<Picture> {
    // SAFETY: takes nothing.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    for card in 0.. {
        // SAFETY: takes a number, and says "not found" past the last card.
        let card: IDXGIAdapter = unsafe { factory.EnumAdapters1(card) }?.cast()?;
        for screen in 0.. {
            // SAFETY: takes a number.
            let Ok(screen) = (unsafe { card.EnumOutputs(screen) }) else {
                break;
            };
            // SAFETY: takes nothing and gives a record by value.
            let place = unsafe { screen.GetDesc() }?.DesktopCoordinates;
            if (place.left, place.top) == (0, 0) {
                return copy(&card, &screen.cast()?);
            }
        }
    }
    Err(E_FAIL.into())
}

fn copy(card: &IDXGIAdapter, screen: &IDXGIOutput1) -> Result<Picture> {
    let (mut device, mut context) = (None, None);
    // SAFETY: with a card given the kind of driver must be "unknown". Both
    // pointers are to live places for one object each.
    unsafe {
        D3D11CreateDevice(
            card,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut device),
            None,
            Some(&raw mut context),
        )
    }?;
    let device = device.ok_or_else(|| Error::from(E_FAIL))?;
    let context = context.ok_or_else(|| Error::from(E_FAIL))?;
    // SAFETY: the device is alive.
    let copies = unsafe { screen.DuplicateOutput(&device) }?;
    let start = Instant::now();
    // The first picture of a screen that rests may come without a time. It is
    // kept in case nothing better follows.
    let mut doubtful = None;
    loop {
        let (mut about, mut picture) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        // SAFETY: both pointers are live, and no picture is held.
        match unsafe { copies.AcquireNextFrame(200, &raw mut about, &raw mut picture) } {
            Ok(()) => {
                let picture = picture.ok_or_else(|| Error::from(E_FAIL));
                let plain = picture.and_then(|picture| read(&device, &context, &picture.cast()?));
                // SAFETY: a picture is held.
                unsafe { copies.ReleaseFrame() }?;
                if about.LastPresentTime != 0 {
                    return plain;
                }
                doubtful = plain.ok().filter(|plain| plain.lit() > 0).or(doubtful);
            }
            Err(why) if why.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
            Err(why) => return Err(why),
        }
        if start.elapsed() > WAIT {
            return doubtful.ok_or_else(|| DXGI_ERROR_WAIT_TIMEOUT.into());
        }
    }
}

/// The picture as plain pixels in main memory.
fn read(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    picture: &ID3D11Texture2D,
) -> Result<Picture> {
    let mut shape = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: the pointer is to a live record.
    unsafe { picture.GetDesc(&raw mut shape) };
    shape.Usage = D3D11_USAGE_STAGING;
    shape.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    (shape.BindFlags, shape.MiscFlags) = (0, 0);
    let (width, height) = (shape.Width as usize, shape.Height as usize);
    let mut bytes = Vec::with_capacity(width * height * 4);
    let mut plain = None;
    // SAFETY: the copy has the picture's own size and format, which has 4
    // bytes a pixel. While it is mapped each row has at least that many, and
    // the rows are `RowPitch` apart.
    unsafe {
        device.CreateTexture2D(&raw const shape, None, Some(&raw mut plain))?;
        let plain = plain.ok_or_else(|| Error::from(E_FAIL))?;
        context.CopyResource(&plain, picture);
        let mut there = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&plain, 0, D3D11_MAP_READ, 0, Some(&raw mut there))?;
        for row in 0..height {
            let row = there.pData.cast::<u8>().add(row * there.RowPitch as usize);
            bytes.extend_from_slice(std::slice::from_raw_parts(row, width * 4));
        }
        context.Unmap(&plain, 0);
    }
    Ok(Picture {
        width,
        height,
        bytes,
    })
}

fn inside(place: &RECT, x: usize, y: usize) -> bool {
    let (x, y) = (x as i32, y as i32);
    (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
}

impl Picture {
    fn pixels(&self) -> impl Iterator<Item = (usize, usize, &[u8])> {
        let width = self.width.max(1);
        let pixels = self.bytes.as_chunks::<4>().0.iter().enumerate();
        pixels.map(move |(at, pixel)| (at % width, at / width, &pixel[..3]))
    }

    /// How much of it isn't black, in percent.
    pub fn lit(&self) -> usize {
        let lit = self.pixels().filter(|(_, _, p)| p.iter().any(|c| *c > 8));
        lit.count() * 100 / (self.width * self.height).max(1)
    }

    /// How many pixels differ outside `sign`. All of them, for another size.
    pub fn changed(&self, before: &Self, sign: &RECT) -> usize {
        if (self.width, self.height) != (before.width, before.height) {
            return self.width * self.height;
        }
        let both = self.pixels().zip(before.pixels());
        both.filter(|((x, y, now), (_, _, old))| {
            !inside(sign, *x, *y) && now.iter().zip(*old).any(|(a, b)| a.abs_diff(*b) > 12)
        })
        .count()
    }

    /// How much of `place` has nearly this colour, in percent.
    pub fn has(&self, place: &RECT, colour: [u8; 3]) -> usize {
        let there = self.pixels().filter(|(x, y, _)| inside(place, *x, *y));
        let (mut all, mut right) = (0, 0);
        for (_, _, pixel) in there {
            all += 1;
            right += usize::from(pixel.iter().zip(colour).all(|(a, b)| a.abs_diff(b) < 24));
        }
        right * 100 / all.max(1)
    }

    /// As a bitmap of half the size, for a person to look at.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let (width, height) = (self.width / 2, self.height / 2);
        let size = (width * height * 4) as u32;
        let mut file = Vec::with_capacity(54 + size as usize);
        file.extend_from_slice(b"BM");
        for number in [54 + size, 0, 54, 40, width as u32] {
            file.extend_from_slice(&number.to_le_bytes());
        }
        // Upside down is the usual way, and a minus turns it.
        file.extend_from_slice(&(-(height as i32)).to_le_bytes());
        file.extend_from_slice(&[1, 0, 32, 0]);
        for number in [0, size, 0, 0, 0, 0] {
            file.extend_from_slice(&u32::to_le_bytes(number));
        }
        for (x, y, pixel) in self.pixels() {
            if x % 2 == 0 && y % 2 == 0 && x / 2 < width && y / 2 < height {
                file.extend_from_slice(pixel);
                file.push(255);
            }
        }
        std::fs::File::create(path)?.write_all(&file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize, colour: [u8; 4]) -> Picture {
        Picture {
            width,
            height,
            bytes: colour.repeat(width * height),
        }
    }

    #[test]
    fn what_the_sign_covers_is_no_change() {
        let sign = RECT {
            left: 1,
            top: 0,
            right: 3,
            bottom: 1,
        };
        let before = plain(4, 2, [0, 0, 0, 0]);
        let mut now = plain(4, 2, [0, 0, 0, 0]);
        now.bytes[4..12].fill(200);
        assert_eq!(
            (now.changed(&before, &sign), now.has(&sign, [200; 3])),
            (0, 100)
        );
        now.bytes[28] = 200;
        assert_eq!((now.changed(&before, &sign), now.lit()), (1, 37));
        assert_eq!(now.changed(&plain(2, 2, [0; 4]), &sign), 8);
    }

    #[test]
    fn a_bitmap_is_as_long_as_it_says() {
        let path = std::env::temp_dir().join(format!("farhand-trial-{}.bmp", std::process::id()));
        plain(5, 3, [1, 2, 3, 0]).save(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.len(), 54 + 2 * 4);
        assert_eq!(file[2..6], (file.len() as u32).to_le_bytes());
        assert_eq!(file[54..58], [1, 2, 3, 255]);
    }
}
