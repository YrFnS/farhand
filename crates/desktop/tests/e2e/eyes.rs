//! What is on a screen.

use std::fs::{self, File};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use farhand_linux::LinuxDesktop;
use farhand_platform::{CaptureOptions, Frame, PixelFormat, Pixels, ScreenCapture};

use crate::pc::{Pc, Rect};

/// Watches one screen, and hears of each change as it is shown.
pub struct Eyes(Box<dyn ScreenCapture>);

impl Eyes {
    pub fn on(desktop: &LinuxDesktop, screen: usize) -> Self {
        let options = CaptureOptions {
            screen: desktop.screens().unwrap()[screen].id,
            max_fps: 1000,
            pointer: false,
        };
        Self(Box::new(desktop.open_capture(&options, true).unwrap()))
    }

    pub fn next(&mut self, most: Duration) -> Option<Frame> {
        self.0.next_frame(most).unwrap()
    }

    /// Looks until `wanted` is there, and says when it was shown.
    #[track_caller]
    pub fn until(&mut self, what: &str, wanted: impl Fn(&Frame) -> bool) -> Instant {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(frame) = self.next(Duration::from_millis(100))
                && wanted(&frame)
            {
                return frame.captured;
            }
        }
        panic!("never seen: {what}");
    }
}

/// Red in the third byte.
pub fn pixel(frame: &Frame, x: i64, y: i64) -> u32 {
    let Pixels::Cpu(pixels) = &frame.pixels else {
        panic!("not in memory");
    };
    let plane = pixels.planes[0];
    let at = plane.offset + y as usize * plane.stride + x as usize * 4;
    let bytes = (*pixels.bytes).as_ref();
    let pixel = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) & 0xFF_FF_FF;
    match pixels.format {
        PixelFormat::Bgrx => pixel,
        PixelFormat::Rgbx => pixel.swap_bytes() >> 8,
        PixelFormat::Nv12 | PixelFormat::I420 => panic!("not a desktop's format"),
    }
}

/// The largest difference of the three colours.
pub fn apart(a: u32, b: u32) -> u32 {
    let part = |shift: u32| (a >> shift & 0xFF).abs_diff(b >> shift & 0xFF);
    part(0).max(part(8)).max(part(16))
}

/// What one screen shows now.
pub fn look(pc: &Pc, screen: usize) -> Frame {
    let mut eyes = Eyes::on(&pc.desktop, screen);
    eyes.next(Duration::from_secs(5)).unwrap()
}

/// The mean difference between all of `host` and the part `at` of `viewer`,
/// which is where the whole picture should be.
pub fn difference(host: &Frame, viewer: &Frame, at: Rect) -> f64 {
    let (mut sum, mut count) = (0.0, 0.0);
    for y in (0..at.height).step_by(3) {
        for x in (0..at.width).step_by(3) {
            // The middle of the viewer's pixel, in the host's.
            let place = |n: i64, side: i64, all: u32| {
                ((n as f64 + 0.5) * f64::from(all) / side as f64) as i64
            };
            let there = pixel(
                host,
                place(x, at.width, host.width),
                place(y, at.height, host.height),
            );
            sum += f64::from(apart(there, pixel(viewer, at.x + x, at.y + y)));
            count += 1.0;
        }
    }
    sum / count
}

/// Keeps a picture for a person to look at, in the folder that
/// `FARHAND_E2E_PICTURES` names.
pub fn keep(name: &str, frame: &Frame) {
    let Some(folder) = std::env::var_os("FARHAND_E2E_PICTURES").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&folder).unwrap();
    let file = File::create(folder.join(format!("{name}.png"))).unwrap();
    let mut png = png::Encoder::new(file, frame.width, frame.height);
    png.set_color(png::ColorType::Rgb);
    let mut bytes = Vec::with_capacity(frame.width as usize * frame.height as usize * 3);
    for y in 0..i64::from(frame.height) {
        for x in 0..i64::from(frame.width) {
            bytes.extend_from_slice(&pixel(frame, x, y).to_be_bytes()[1..]);
        }
    }
    let mut png = png.write_header().unwrap();
    png.write_image_data(&bytes).unwrap();
}
