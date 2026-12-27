//! On whatever graphics card there is, a made-up one too. The pictures that
//! Windows would hand out are made here.

use std::sync::Arc;

use windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

use super::super::pointer_shape::{Kind, laid_over};
use super::*;

fn canvas() -> Canvas {
    // SAFETY: takes nothing, and a number.
    let adapter = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
        factory.EnumAdapters1(0).unwrap()
    };
    Canvas::new(Gpu::new(&adapter.cast().unwrap()).unwrap())
}

/// Every pixel another colour.
fn screen(canvas: &Canvas, (width, height): (u32, u32)) -> (ID3D11Texture2D, Vec<[u8; 4]>) {
    let pixels: Vec<[u8; 4]> = (0..width * height)
        .map(|i| {
            [
                (i % 251) as u8,
                (i * 7 % 256) as u8,
                (i / width * 9) as u8,
                255,
            ]
        })
        .collect();
    let texture = canvas.gpu.filled((width, height), pixels.as_flattened());
    (texture.unwrap(), pixels)
}

fn colours(frame: &Frame) -> Vec<[u8; 3]> {
    let Pixels::Cpu(cpu) = &frame.pixels else {
        panic!("not in main memory: {:?}", frame.pixels);
    };
    assert_eq!(cpu.planes[0].stride, frame.width as usize * 4);
    let (pixels, _) = (*cpu.bytes).as_ref().as_chunks::<4>();
    assert_eq!(pixels.len() as u32, frame.width * frame.height);
    pixels.iter().map(|[b, g, r, _]| [*b, *g, *r]).collect()
}

fn read(canvas: &mut Canvas, pointer: Option<(i32, i32)>) -> Vec<[u8; 3]> {
    let frame = canvas.frame(Instant::now(), pointer, true).unwrap();
    colours(&frame.unwrap())
}

#[test]
fn a_screen_is_copied_to_the_pixel_whichever_way_it_is_turned() {
    let mut canvas = canvas();
    // Not a whole number of anything, so that rows have gaps in them.
    let size = (67, 41);
    let (texture, pixels) = screen(&canvas, size);
    for turn in [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarters] {
        canvas.take(&texture, turn, 1.0).unwrap();
        let (width, height) = turn.seen(size);
        assert_eq!(canvas.size(), Some((width, height)));
        let got = read(&mut canvas, None);
        let [column, row] = turn.rows((width, height));
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let at = |r: [i32; 4]| r[0] * x + r[1] * y + r[2];
                let from = pixels[(at(row) * size.0 as i32 + at(column)) as usize];
                let to = got[(y * width as i32 + x) as usize];
                assert_eq!(to, from[..3], "{turn:?} {x} {y}");
            }
        }
    }
}

#[test]
fn every_kind_of_pointer_is_drawn_as_it_should_be() {
    let mut canvas = canvas();
    let (width, height) = (64, 48);
    let (texture, pixels) = screen(&canvas, (width, height));
    canvas.take(&texture, Turn::None, 1.0).unwrap();
    // 16 by 16 pixels, with something of everything in them.
    let bits: Vec<u8> = (0..64_u32).map(|i| (i * 37 + 11) as u8).collect();
    let mut colour: Vec<u8> = (0..1024_u32).map(|i| (i * 31 % 253) as u8).collect();
    let mono = Shape::read(Kind::Monochrome, 16, 32, 2, &bits).unwrap();
    let full = Shape::read(Kind::Colour, 16, 16, 64, &colour).unwrap();
    for (i, alpha) in colour.iter_mut().skip(3).step_by(4).enumerate() {
        *alpha = if i % 3 == 0 { 0 } else { 255 };
    }
    let masked = Shape::read(Kind::MaskedColour, 16, 16, 64, &colour).unwrap();
    for shape in [mono, full, masked] {
        canvas.set_pointer(&shape).unwrap();
        // In the middle, and hanging over two corners.
        for corner in [(20, 10), (-5, -9), (57, 40)] {
            let got = read(&mut canvas, Some(corner));
            for (i, got) in got.iter().enumerate() {
                let (x, y) = (i as i32 % width as i32, i as i32 / width as i32);
                let [b, g, r, _] = pixels[i];
                let (px, py) = (x - corner.0, y - corner.1);
                let inside = (0..16).contains(&px) && (0..16).contains(&py);
                let want = if inside {
                    let at = (py * 16 + px) as usize * 4;
                    let four = |of: &[u8]| std::array::from_fn(|i| of[at + i]);
                    laid_over([b, g, r], four(&shape.over), four(&shape.flip))
                } else {
                    [b, g, r]
                };
                // A half may be rounded either way.
                let near = got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(near, "{corner:?} {x} {y}: {got:?}, not {want:?}");
            }
        }
    }
    // And the picture under it is as it was.
    let plain: Vec<[u8; 3]> = pixels.iter().map(|[b, g, r, _]| [*b, *g, *r]).collect();
    assert_eq!(read(&mut canvas, None), plain);
}

#[test]
fn textures_are_lent_and_come_back() {
    let mut canvas = canvas();
    let (texture, _) = screen(&canvas, (32, 32));
    let now = Instant::now();
    assert!(canvas.frame(now, None, false).unwrap().is_none());
    canvas.take(&texture, Turn::None, 1.0).unwrap();
    let address = |frame: &Frame| match &frame.pixels {
        Pixels::Texture(lent) => lent.texture,
        Pixels::Cpu(_) | Pixels::DmaBuf(_) => panic!("not a texture"),
    };
    let first = canvas.frame(now, None, false).unwrap().unwrap();
    let second = canvas.frame(now, None, false).unwrap().unwrap();
    assert_ne!(address(&first), address(&second));
    assert_ne!(address(&first), texture.as_raw());
    let kept = first.clone();
    let was = address(&first);
    drop(first);
    let third = canvas.frame(now, None, false).unwrap().unwrap();
    assert_ne!(address(&third), was);
    drop(kept);
    let fourth = canvas.frame(now, None, false).unwrap().unwrap();
    assert_eq!(address(&fourth), was);
    // One that is still out when everything else has gone.
    drop(canvas);
    let Pixels::Texture(lent) = &fourth.pixels else {
        panic!("not a texture");
    };
    assert_eq!(Arc::strong_count(&lent.owner), 1);
}

/// As the card stores half a number. For those from 2^-14 up, and 0.
fn half(number: f32) -> u16 {
    let bits = number.abs().to_bits();
    let small = if bits == 0 {
        0
    } else {
        // Rounded, with the exponent's middle at 15 instead of 127.
        ((bits + 0x1000) >> 13) - (112 << 10)
    };
    small as u16 | if number < 0.0 { 0x8000 } else { 0 }
}

/// A picture as Windows hands out an HDR screen: light, red first.
fn hdr(canvas: &Canvas, (width, height): (u32, u32), light: &[[f32; 3]]) -> ID3D11Texture2D {
    let halves: Vec<[u16; 4]> = light
        .iter()
        .map(|[r, g, b]| [half(*r), half(*g), half(*b), half(1.0)])
        .collect();
    assert_eq!(halves.len() as u32, width * height);
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: halves.as_ptr().cast(),
        SysMemPitch: width * 8,
        SysMemSlicePitch: 0,
    };
    let mut about = D3D11_TEXTURE2D_DESC::default();
    let mut texture = None;
    // SAFETY: the pixels are enough for the size, and all pointers are to
    // live places.
    unsafe {
        let like = canvas.gpu.texture((width, height)).unwrap();
        like.GetDesc(&raw mut about);
        about.Format = DXGI_FORMAT_R16G16B16A16_FLOAT;
        let device = &canvas.gpu.device;
        device
            .CreateTexture2D(
                &raw const about,
                Some(&raw const data),
                Some(&raw mut texture),
            )
            .unwrap();
    }
    texture.unwrap()
}

/// The light of a colour of eight bits, by sRGB's own curve.
fn light(colour: u8) -> f32 {
    let part = f32::from(colour) / 255.0;
    if part <= 0.04045 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
fn an_hdr_screen_shows_plain_colours_as_they_are() {
    let mut canvas = canvas();
    let size = (32, 24);
    // Every step of each colour.
    let plain: Vec<[u8; 3]> = (0..size.0 * size.1)
        .map(|i| [i as u8, (i * 7) as u8, (255 - i % 256) as u8])
        .collect();
    // 80, 200 and 480 candela, all of which the slider allows.
    for white in [1.0, 2.5, 6.0] {
        let shown: Vec<[f32; 3]> = plain
            .iter()
            .map(|[b, g, r]| [r, g, b].map(|colour| light(*colour) * white))
            .collect();
        let texture = hdr(&canvas, size, &shown);
        canvas.take(&texture, Turn::None, white).unwrap();
        assert_eq!(read(&mut canvas, None), plain, "{white}");
        canvas.take(&texture, Turn::Half, white).unwrap();
        let mut turned = read(&mut canvas, None);
        turned.reverse();
        assert_eq!(turned, plain, "{white}");
    }
}

#[test]
fn what_is_brighter_than_white_keeps_its_hue() {
    let mut canvas = canvas();
    let half = light(188);
    let shown = [
        // Far brighter than white, and grey enough to be white.
        [40.0, 40.0, 40.0],
        // A flame: twice as much red as white has, and some green.
        [5.0, 5.0 * half, 0.0],
        // A green that eight bits don't have: less than no red.
        [-0.5, 2.5, -0.1],
        [0.0, 0.0, 0.0],
    ];
    let texture = hdr(&canvas, (4, 1), &shown);
    canvas.take(&texture, Turn::None, 2.5).unwrap();
    let want = [[255, 255, 255], [0, 188, 255], [0, 255, 0], [0, 0, 0]];
    assert_eq!(read(&mut canvas, None), want);
}
