use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Pixels, Plane};

use super::*;
use crate::input::view::Rect;

/// 4 x 2: a white and a red half, with rows that are longer than they show.
fn frame(format: PixelFormat) -> Frame {
    let mut bytes = vec![0xEE; 6 * 2];
    for row in 0..2 {
        bytes[row * 6..][..4].copy_from_slice(&[235, 235, 63, 63]);
    }
    let planes = match format {
        PixelFormat::I420 => {
            bytes.extend([128, 102, 128, 240]);
            vec![(0, 6), (12, 2), (14, 2)]
        }
        PixelFormat::Nv12 | PixelFormat::Bgrx | PixelFormat::Rgbx => {
            bytes.extend([128, 128, 102, 240]);
            vec![(0, 6), (12, 4)]
        }
    };
    Frame {
        captured: Instant::now(),
        width: 4,
        height: 2,
        pixels: Pixels::Cpu(CpuPixels {
            format,
            planes: planes
                .into_iter()
                .map(|(offset, stride)| Plane { offset, stride })
                .collect(),
            bytes: Arc::new(bytes),
        }),
    }
}

fn near(colour: u32, wanted: u32) -> bool {
    [16, 8, 0].into_iter().all(|shift| {
        let part = |colour: u32| (colour >> shift & 0xFF) as i32;
        (part(colour) - part(wanted)).abs() <= 3
    })
}

fn draw(frame: &Frame, at: (f32, f32, f32, f32), window: (u32, u32)) -> Vec<u32> {
    let (x, y, w, h) = at;
    let picture = Rect { x, y, w, h };
    let picture = Picture::new(frame, Place { window, picture }).unwrap();
    let mut room = Room::default();
    let mut out = vec![7; (window.0 * window.1) as usize];
    for (y, row) in out.chunks_mut(window.0 as usize).enumerate() {
        picture.row(y, &mut room, row);
    }
    out
}

#[test]
fn colours_come_out_right_from_both_kinds() {
    for format in [PixelFormat::Nv12, PixelFormat::I420] {
        let out = draw(&frame(format), (0.0, 0.0, 4.0, 2.0), (4, 2));
        for row in out.chunks(4) {
            assert!(near(row[0], 0xFF_FFFF), "{format:?} {:06x}", row[0]);
            assert!(near(row[3], 0xFF_0000), "{format:?} {:06x}", row[3]);
        }
    }
}

#[test]
fn the_whole_picture_and_black_bars() {
    let out = draw(&frame(PixelFormat::Nv12), (0.0, 1.0, 8.0, 4.0), (8, 6));
    assert!(out[..8].iter().all(|pixel| *pixel == 0));
    assert!(out[40..].iter().all(|pixel| *pixel == 0));
    assert!(near(out[8], 0xFF_FFFF) && near(out[15], 0xFF_0000));
    assert!(near(out[32], 0xFF_FFFF) && near(out[39], 0xFF_0000));
}

#[test]
fn a_zoomed_picture_is_cut_at_the_window() {
    // Four times as large, moved so that only its right half shows.
    let out = draw(&frame(PixelFormat::Nv12), (-8.0, 0.0, 16.0, 8.0), (8, 8));
    assert!(near(out[7], 0xFF_0000));
    assert!(near(out[60], 0xFF_0000));
}

#[test]
fn a_picture_shorter_than_it_says_is_refused() {
    let mut short = frame(PixelFormat::Nv12);
    short.height = 4;
    assert!(planes(&short).is_err());
    let mut wide = frame(PixelFormat::Nv12);
    wide.width = 8;
    assert!(planes(&wide).is_err());
}

#[test]
fn the_overlay_covers_what_it_should() {
    let mut row = [0x10_2030, 0x10_2030, 0xFF_FFFF];
    blend(&mut row, &[0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 128]);
    assert_eq!(row[0], 0x10_2030);
    assert_eq!(row[1], 0xFF_0000);
    assert!(near(row[2], 0x7F_7F7F));
}

/// A picture with news everywhere, and how the colours come out by the book.
#[test]
fn every_size_and_place_comes_out_by_the_book() {
    let (width, height) = (62_u32, 34_u32);
    let bytes: Vec<u8> = (0..width * height * 3 / 2)
        .map(|n| (16 + (n * n / 7 + n * 13) % 220) as u8)
        .collect();
    let plane = |offset: usize, stride: u32| Plane {
        offset,
        stride: stride as usize,
    };
    let frame = Frame {
        captured: Instant::now(),
        width,
        height,
        pixels: Pixels::Cpu(CpuPixels {
            format: PixelFormat::Nv12,
            planes: vec![plane(0, width), plane((width * height) as usize, width)],
            bytes: Arc::new(bytes.clone()),
        }),
    };
    let light = |x: usize, y: usize| f32::from(bytes[y * width as usize + x]);
    let book = |x: f32, y: f32| {
        let (left, top) = (x as usize, y as usize);
        let next = ((left + 1).min(61), (top + 1).min(33));
        let row = |y: usize| light(left, y) * (1.0 - x.fract()) + light(next.0, y) * x.fract();
        let luma = (row(top) * (1.0 - y.fract()) + row(next.1) * y.fract() - 16.0) * 1.1644;
        let at = (width * height) as usize + top / 2 * width as usize + left / 2 * 2;
        let (u, v) = (
            f32::from(bytes[at]) - 128.0,
            f32::from(bytes[at + 1]) - 128.0,
        );
        [
            luma + 1.7927 * v,
            luma - 0.2132 * u - 0.5329 * v,
            luma + 2.1124 * u,
        ]
    };
    for (at, window) in [
        ((0.0, 0.0, 62.0, 34.0), (62, 34)),
        ((3.0, 5.0, 62.0, 34.0), (70, 41)),
        ((-7.0, -3.0, 62.0, 34.0), (40, 20)),
        ((-6.0, -4.0, 62.0, 34.0), (40, 20)),
        ((1.0, 0.0, 95.0, 52.0), (97, 52)),
        ((-20.5, -9.25, 200.0, 110.0), (90, 60)),
        ((0.0, 2.0, 31.0, 17.0), (31, 21)),
    ] {
        let out = draw(&frame, at, window);
        for (n, pixel) in out.iter().enumerate() {
            let (x, y) = (n as u32 % window.0, n as u32 / window.0);
            let part = |n: u32, start: f32, size: f32| (n as f32 + 0.5 - start) / size;
            let (h, v) = (part(x, at.0, at.2), part(y, at.1, at.3));
            if !(0.0..1.0).contains(&h) || !(0.0..1.0).contains(&v) {
                assert_eq!(*pixel, 0, "{at:?} {x} {y}");
                continue;
            }
            let place =
                |part: f32, side: u32| (part * side as f32 - 0.5).clamp(0.0, side as f32 - 1.0);
            let wanted = book(place(h, width), place(v, height));
            for (shift, wanted) in [16, 8, 0].into_iter().zip(wanted) {
                let part = (pixel >> shift & 0xFF) as f32;
                let off = (part - wanted.clamp(0.0, 255.0)).abs();
                assert!(off < 4.0, "{at:?} {x} {y}: {part} for {wanted}");
            }
        }
    }
}
