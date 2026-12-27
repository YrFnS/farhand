//! Pictures for the tests: shapes that move over a slope of colours.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Frame, PixelFormat, Pixels, Plane};

pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red, nothing.
    pub bytes: Vec<u8>,
}

pub(crate) fn pattern(width: u32, height: u32, time: u32) -> Picture {
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            // A window of blocks slides right over a still background.
            let inside = (height / 4..height * 3 / 4).contains(&y);
            let block = ((x + width - time * 4 % width) / 16 + y / 16).is_multiple_of(2);
            let pixel = match (inside, block) {
                (true, true) => [40, 60, 200],
                (true, false) => [200, 190, 60],
                (false, _) => [x * 255 / width, y * 255 / height, 128],
            };
            bytes.extend(pixel.map(|c| c as u8));
            bytes.push(0);
        }
    }
    Picture {
        width,
        height,
        bytes,
    }
}

pub(crate) fn flat(width: u32, height: u32, [r, g, b]: [u8; 3]) -> Picture {
    Picture {
        width,
        height,
        bytes: [b, g, r, 0].repeat((width * height) as usize),
    }
}

impl Picture {
    pub fn frame(self) -> Frame {
        let planes = vec![Plane {
            offset: 0,
            stride: self.width as usize * 4,
        }];
        frame(
            self.width,
            self.height,
            PixelFormat::Bgrx,
            planes,
            self.bytes,
        )
    }
}

pub(crate) fn frame(
    width: u32,
    height: u32,
    format: PixelFormat,
    planes: Vec<Plane>,
    bytes: Vec<u8>,
) -> Frame {
    Frame {
        captured: Instant::now(),
        width,
        height,
        pixels: Pixels::Cpu(CpuPixels {
            format,
            planes,
            bytes: Arc::new(bytes),
        }),
    }
}

/// Brightness, blue difference and red difference, worked out here again so
/// that the test doesn't ask the code under test. BT.709, limited range.
pub(crate) fn yuv([b, g, r]: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = [r, g, b].map(|c| f64::from(c) / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    [
        16.0 + 219.0 * y,
        128.0 + 224.0 * (b - y) / 1.8556,
        128.0 + 224.0 * (r - y) / 1.5748,
    ]
}

/// One value of a decoded picture's plane: 0 is brightness.
pub(crate) fn sample(frame: &Frame, plane: usize, x: usize, y: usize) -> u8 {
    let Pixels::Cpu(pixels) = &frame.pixels else {
        panic!("not in main memory");
    };
    let bytes = (*pixels.bytes).as_ref();
    let at = |p: Plane, x: usize| bytes[p.offset + p.stride * y + x];
    match (pixels.format, plane) {
        (PixelFormat::Nv12, 1 | 2) => at(pixels.planes[1], x * 2 + plane - 1),
        _ => at(pixels.planes[plane], x),
    }
}

/// How alike the brightness of a decoded picture and its original are, in dB.
/// Above 30 people hardly see a difference.
pub(crate) fn likeness(frame: &Frame, original: &Picture) -> f64 {
    assert_eq!(
        (frame.width, frame.height),
        (original.width, original.height)
    );
    likeness_in(frame, original, 0..frame.height as usize)
}

/// The same for some of their rows.
pub(crate) fn likeness_in(frame: &Frame, original: &Picture, rows: Range<usize>) -> f64 {
    let mut error = 0.0;
    for y in rows.clone() {
        for x in 0..frame.width as usize {
            let at = (y * frame.width as usize + x) * 4;
            let pixel = &original.bytes[at..at + 3];
            let wanted = yuv([pixel[0], pixel[1], pixel[2]])[0];
            error += (wanted - f64::from(sample(frame, 0, x, y))).powi(2);
        }
    }
    let mean = error / (rows.len() as f64 * f64::from(frame.width));
    10.0 * (255.0f64.powi(2) / mean.max(1e-9)).log10()
}

/// A page of dark letters on white, as far as an encoder can tell: strokes a
/// few pixels wide, with lines between them.
pub(crate) fn page(width: u32, height: u32) -> Picture {
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let cell = (x / 3 * 7919 + y / 3 * 104_729) % 65_521;
            let ink = y % 18 < 12 && x % 12 < 9 && (cell * cell % 65_521) % 5 < 2;
            bytes.extend(if ink {
                [30, 30, 30, 0]
            } else {
                [250, 250, 250, 0]
            });
        }
    }
    Picture {
        width,
        height,
        bytes,
    }
}
