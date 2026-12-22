use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Frame, PixelFormat, Pixels, Plane};
use ffmpeg_sys_next::AVPixelFormat;

use crate::convert::Memory;
use crate::pool::{PicturePool, finish};
use crate::scale::{Colours, Scaler, Side, lend};
use crate::testing::{flat, frame, pattern, sample, yuv};

fn converted(from: &Frame, size: (u32, u32)) -> Frame {
    let mut memory = Memory::new(from, AVPixelFormat::AV_PIX_FMT_NV12, size).unwrap();
    let pixels = finish(memory.convert(from).unwrap()).unwrap();
    Frame {
        captured: from.captured,
        width: size.0,
        height: size.1,
        pixels: Pixels::Cpu(pixels),
    }
}

#[test]
fn colours_become_bt709_limited() {
    for rgb in [
        [255, 255, 255],
        [0, 0, 0],
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [90, 140, 30],
    ] {
        let out = converted(&flat(64, 48, rgb).frame(), (64, 48));
        let wanted = yuv([rgb[2], rgb[1], rgb[0]]);
        for (plane, wanted) in wanted.into_iter().enumerate() {
            let got = f64::from(sample(&out, plane, 10, 10));
            assert!(
                (got - wanted).abs() <= 1.5,
                "{rgb:?} plane {plane}: {got}, not {wanted}"
            );
        }
    }
}

#[test]
fn red_first_is_told_from_blue_first() {
    let bytes = [255, 0, 0, 0].repeat(64 * 48);
    let plane = Plane {
        offset: 0,
        stride: 64 * 4,
    };
    let red = frame(64, 48, PixelFormat::Rgbx, vec![plane], bytes);
    assert!(sample(&converted(&red, (64, 48)), 2, 5, 5) > 230);
}

#[test]
fn a_picture_that_is_ours_already_passes_unchanged() {
    let mut bytes: Vec<u8> = (0..64 * 48).map(|i| 16 + (i % 200) as u8).collect();
    bytes.extend((0..64 * 24).map(|i| 60 + (i % 100) as u8));
    let planes = [0, 64 * 48]
        .map(|offset| Plane { offset, stride: 64 })
        .to_vec();
    let from = frame(64, 48, PixelFormat::Nv12, planes, bytes.clone());
    let out = converted(&from, (64, 48));
    for (x, y) in [(0, 0), (63, 47), (17, 30)] {
        assert_eq!(sample(&out, 0, x, y), bytes[y * 64 + x]);
    }
    assert_eq!(sample(&out, 1, 9, 9), bytes[64 * 48 + 9 * 64 + 18]);
}

#[test]
fn scaling_shows_the_whole_picture() {
    // White with a black frame at its very edge.
    let (w, h) = (640usize, 360usize);
    let mut picture = flat(w as u32, h as u32, [255; 3]);
    for y in 0..h {
        for x in 0..w {
            if x < 8 || y < 8 || x >= w - 8 || y >= h - 8 {
                picture.bytes[(y * w + x) * 4..][..3].fill(0);
            }
        }
    }
    let out = converted(&picture.frame(), (320, 180));
    for (x, y) in [(0, 90), (319, 90), (160, 0), (160, 179)] {
        assert!(sample(&out, 0, x, y) < 40, "the edge at {x},{y} is gone");
    }
    for (x, y) in [(7, 90), (312, 90), (160, 7), (160, 172)] {
        assert!(
            sample(&out, 0, x, y) > 215,
            "the edge at {x},{y} is too thick"
        );
    }
}

#[test]
fn a_picture_shorter_than_it_says_is_refused() {
    for (stride, length) in [(64 * 4, 64 * 48 * 4 - 1), (64 * 4 - 1, 64 * 48 * 4)] {
        let pixels = CpuPixels {
            format: PixelFormat::Bgrx,
            planes: vec![Plane { offset: 0, stride }],
            bytes: Arc::new(vec![0u8; length]),
        };
        assert!(lend(&pixels, 64, 48).is_err());
    }
    let no_colours = CpuPixels {
        format: PixelFormat::Nv12,
        planes: vec![Plane {
            offset: 0,
            stride: 64,
        }],
        bytes: Arc::new(vec![0u8; 64 * 48 * 2]),
    };
    assert!(lend(&no_colours, 64, 48).is_err());
}

#[test]
fn lent_bytes_are_given_back() {
    let bytes = Arc::new(vec![0u8; 64 * 48 * 4]);
    let pixels = CpuPixels {
        format: PixelFormat::Bgrx,
        planes: vec![Plane {
            offset: 0,
            stride: 64 * 4,
        }],
        bytes: bytes.clone(),
    };
    let lent = lend(&pixels, 64, 48).unwrap();
    let again = lent.share().unwrap();
    drop((pixels, lent));
    assert_eq!(Arc::strong_count(&bytes), 2);
    drop(again);
    assert_eq!(Arc::strong_count(&bytes), 1);
}
/// A phone's encoder may tag its pictures as old television.
#[test]
fn other_colours_become_ours() {
    use ffmpeg_sys_next as ff;
    let format = AVPixelFormat::AV_PIX_FMT_YUV420P;
    let side = |colours| Side {
        format,
        width: 640,
        height: 360,
        colours,
    };
    let from = Colours {
        matrix: ff::SWS_CS_ITU601,
        full_range: true,
    };
    let mut scaler = Scaler::new(side(from), side(Colours::VIDEO)).unwrap();
    let pool = PicturePool::new(format, 640, 360).unwrap();
    // Pure green in BT.601, full range.
    let green = pool.get().unwrap();
    for (plane, value) in [150, 44, 21].into_iter().enumerate() {
        let raw = green.get();
        let rows = if plane == 0 { 360 } else { 180 };
        // SAFETY: the plane has so many rows of `linesize` bytes.
        unsafe { raw.data[plane].write_bytes(value, raw.linesize[plane] as usize * rows) };
    }
    let mut out = pool.get().unwrap();
    scaler.run(&green, &mut out).unwrap();
    let wanted = yuv([0, 255, 0]);
    let shown = Frame {
        captured: Instant::now(),
        width: 640,
        height: 360,
        pixels: Pixels::Cpu(finish(out).unwrap()),
    };
    for (plane, wanted) in wanted.into_iter().enumerate() {
        let got = f64::from(sample(&shown, plane, 100, 100));
        assert!(
            (got - wanted).abs() <= 2.5,
            "plane {plane}: {got}, not {wanted}"
        );
    }
}

/// Not a test: how long the way into an encoder takes. Run it with
/// `cargo test --release -p farhand-media -- --ignored --nocapture speed`.
#[test]
#[ignore = "measures"]
fn conversion_speed() {
    for size in [(2560, 1440), (1920, 1080)] {
        let from = pattern(2560, 1440, 0).frame();
        let mut memory = Memory::new(&from, AVPixelFormat::AV_PIX_FMT_NV12, size).unwrap();
        let mut times: Vec<_> = (0..200)
            .map(|_| {
                let start = Instant::now();
                memory.convert(&from).unwrap();
                start.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "2560x1440 to {size:?}: {:?}, at best {:?}",
            times[100], times[0]
        );
    }
}
