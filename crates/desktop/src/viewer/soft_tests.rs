use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Pixels, Plane};

use super::*;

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
    let (format, planes) = planes(frame).unwrap();
    let picture = Picture {
        format,
        planes,
        columns: spots(at.0, at.2, window.0, frame.width),
        rows: spots(at.1, at.3, window.1, frame.height),
    };
    let mut out = vec![7; (window.0 * window.1) as usize];
    for (y, row) in out.chunks_mut(window.0 as usize).enumerate() {
        picture.row(y, row);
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
