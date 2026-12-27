//! A host's picture of its pointer as one of this PC, as large as any other
//! thing on this screen.

use farhand_proto::PointerPicture;
use winit::window::{BadImage, CustomCursor, CustomCursorSource};

/// More than any pointer, and no more than every system takes.
const MOST: f64 = 256.0;

/// Wayland takes a picture for a sharper screen only if its sides can be
/// divided by the screen's scale, and this can be by all there are.
const EVEN: usize = 12;

pub fn drawn(picture: &PointerPicture, scale: f64) -> Result<CustomCursorSource, BadImage> {
    let sized = resized(picture, scale);
    let [width, height, x, y] = [sized.size.0, sized.size.1, sized.hot.0, sized.hot.1]
        // At most 256 and a little, as said above.
        .map(|n| u16::try_from(n).unwrap_or(u16::MAX));
    CustomCursor::from_rgba(sized.rgba, width, height, x, y)
}

struct Sized {
    size: (usize, usize),
    hot: (usize, usize),
    rgba: Vec<u8>,
}

/// Each pixel is the part of the picture that it covers.
fn resized(picture: &PointerPicture, scale: f64) -> Sized {
    let from = (usize::from(picture.width), usize::from(picture.height));
    let longest = from.0.max(from.1) as f64;
    let times = (scale * 100.0 / f64::from(picture.scale)).min(MOST / longest);
    let to = |n: usize| ((n as f64 * times).round() as usize).max(1);
    let size = (to(from.0), to(from.1));
    let padded = (size.0.next_multiple_of(EVEN), size.1.next_multiple_of(EVEN));
    let mut rgba = vec![0; padded.0 * padded.1 * 4];
    let (across, down) = (covers(from.0, size.0), covers(from.1, size.1));
    for (y, rows) in down.iter().enumerate() {
        for (x, columns) in across.iter().enumerate() {
            let mut sums = [0.0; 4];
            for (row, high) in rows {
                for (column, wide) in columns {
                    let pixel = &picture.rgba[(row * from.0 + column) * 4..][..4];
                    let solid = f64::from(pixel[3]) * high * wide;
                    for (sum, part) in sums.iter_mut().zip(&pixel[..3]) {
                        *sum += f64::from(*part) * solid;
                    }
                    sums[3] += solid;
                }
            }
            let into = &mut rgba[(y * padded.0 + x) * 4..][..4];
            if sums[3] > 0.0 {
                for part in 0..3 {
                    into[part] = (sums[part] / sums[3]).round() as u8;
                }
                into[3] = sums[3].round() as u8;
            }
        }
    }
    let hot = |n: u8, side: usize| ((f64::from(n) * times) as usize).min(side - 1);
    Sized {
        size: padded,
        hot: (hot(picture.hot.0, size.0), hot(picture.hot.1, size.1)),
        rgba,
    }
}

/// Which of `from` pixels each of `to` covers, and how much of it they are.
fn covers(from: usize, to: usize) -> Vec<Vec<(usize, f64)>> {
    let step = from as f64 / to as f64;
    let one = |n: usize| {
        let (start, end) = (n as f64 * step, (n + 1) as f64 * step);
        let last = (end.ceil() as usize).min(from);
        (start as usize..last)
            .map(|at| {
                let part = end.min((at + 1) as f64) - start.max(at as f64);
                (at, part.max(0.0) / step)
            })
            .collect()
    };
    (0..to).map(one).collect()
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;
