use farhand_platform::{Frame, PixelFormat, Pixels, Plane};
use ffmpeg_sys_next::AVPixelFormat;

use crate::pool::{PicturePool, finish};
use crate::rgb::to_nv12;
use crate::testing::{frame, sample, yuv};

fn nv12(from: &Frame) -> Frame {
    let Pixels::Cpu(pixels) = &from.pixels else {
        panic!("not in main memory");
    };
    let (width, height) = (from.width, from.height);
    let pool = PicturePool::new(AVPixelFormat::AV_PIX_FMT_NV12, width, height).unwrap();
    let mut to = pool.get().unwrap();
    to_nv12(pixels, width, height, &mut to).unwrap();
    Frame {
        captured: from.captured,
        width,
        height,
        pixels: Pixels::Cpu(finish(to).unwrap()),
    }
}

/// Blocks of two by two in any colour, so that the shared colour is exact.
/// The rows are longer than the picture, and it starts late in the bytes.
fn blocks(
    width: usize,
    height: usize,
    format: PixelFormat,
) -> (Frame, impl Fn(usize, usize) -> [u8; 3]) {
    let colour = move |x: usize, y: usize| {
        let n = (x / 2 * 31 + y / 2 * 1009) as u32;
        let n = n.wrapping_mul(2_654_435_761);
        [(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8]
    };
    let (offset, stride) = (12, width * 4 + 20);
    let mut bytes = vec![0xaa; offset + stride * height];
    for y in 0..height {
        for x in 0..width {
            let [b, g, r] = colour(x, y);
            let pixel = match format {
                PixelFormat::Rgbx => [r, g, b, 7],
                PixelFormat::Bgrx | PixelFormat::Nv12 | PixelFormat::I420 => [b, g, r, 7],
            };
            bytes[offset + y * stride + x * 4..][..4].copy_from_slice(&pixel);
        }
    }
    let planes = vec![Plane { offset, stride }];
    (
        frame(width as u32, height as u32, format, planes, bytes),
        colour,
    )
}

#[test]
fn every_pixel_gets_the_colour_it_had() {
    // The second is split among threads, unevenly.
    for (width, height) in [(66, 34), (130, 998)] {
        for format in [PixelFormat::Bgrx, PixelFormat::Rgbx] {
            let (from, colour) = blocks(width, height, format);
            let out = nv12(&from);
            for y in 0..height {
                for x in 0..width {
                    let wanted = yuv(colour(x, y));
                    let light = f64::from(sample(&out, 0, x, y));
                    assert!(
                        (light - wanted[0]).abs() < 1.5,
                        "{x},{y}: {light}, {wanted:?}"
                    );
                    for plane in [1, 2] {
                        let got = f64::from(sample(&out, plane, x / 2, y / 2));
                        let wanted = wanted[plane];
                        assert!(
                            (got - wanted).abs() < 2.0,
                            "{x},{y} {plane}: {got}, {wanted}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn grey_has_no_colour() {
    for grey in 0..=255u8 {
        let plane = Plane {
            offset: 0,
            stride: 8,
        };
        let bytes = [grey, grey, grey, 0].repeat(4);
        let out = nv12(&frame(2, 2, PixelFormat::Bgrx, vec![plane], bytes));
        assert_eq!([sample(&out, 1, 0, 0), sample(&out, 2, 0, 0)], [128, 128]);
    }
}

#[test]
fn a_picture_shorter_than_it_says_is_refused() {
    let plane = Plane {
        offset: 0,
        stride: 64 * 4,
    };
    let short = frame(
        64,
        48,
        PixelFormat::Bgrx,
        vec![plane],
        vec![0; 64 * 48 * 4 - 1],
    );
    let Pixels::Cpu(pixels) = &short.pixels else {
        panic!("not in main memory");
    };
    let pool = PicturePool::new(AVPixelFormat::AV_PIX_FMT_NV12, 64, 48).unwrap();
    assert!(to_nv12(pixels, 64, 48, &mut pool.get().unwrap()).is_err());
    let mut other = pool.get().unwrap();
    assert!(to_nv12(pixels, 32, 48, &mut other).is_err());
}
