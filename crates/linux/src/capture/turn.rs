//! Turns a picture the way a person sees the screen, and makes 10-bit colours
//! 8-bit ones.

use farhand_platform::PixelFormat;
use wayland_client::protocol::wl_output::Transform;
use wayland_client::protocol::wl_shm::Format;

const PIXEL: usize = 4;
/// Pixels are copied in squares of this side, so that turning a picture
/// sideways doesn't miss the cache at every pixel.
const BLOCK: usize = 32;

/// What the desktop says about the memory it fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

impl Shape {
    pub fn bytes(&self) -> usize {
        self.stride as usize * self.height as usize
    }

    /// Whether every row fits in its stride, and the whole in what one
    /// `wl_shm` pool can hold.
    pub fn is_sound(&self) -> bool {
        let row = u64::from(self.width) * PIXEL as u64;
        let all = u64::from(self.stride) * u64::from(self.height);
        self.width > 0 && self.height > 0 && u64::from(self.stride) >= row && all <= 1 << 30
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colours {
    /// Four bytes that need no change.
    Ready(PixelFormat),
    /// Ten bits a colour in one 32-bit number, blue lowest.
    TenBlueLow,
    /// The same with red lowest.
    TenRedLow,
}

/// `None` for formats farhand can't read.
pub fn colours(format: Format) -> Option<Colours> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "there are a hundred more, and desktops use these"
    )]
    match format {
        Format::Xrgb8888 | Format::Argb8888 => Some(Colours::Ready(PixelFormat::Bgrx)),
        Format::Xbgr8888 | Format::Abgr8888 => Some(Colours::Ready(PixelFormat::Rgbx)),
        Format::Xrgb2101010 | Format::Argb2101010 => Some(Colours::TenBlueLow),
        Format::Xbgr2101010 | Format::Abgr2101010 => Some(Colours::TenRedLow),
        _ => None,
    }
}

/// How to get from a place in the upright picture to the pixel in the
/// desktop's: a start and a step for each direction, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Walk {
    size: (usize, usize),
    start: isize,
    right: isize,
    down: isize,
}

fn walk(shape: &Shape, transform: Transform, upside_down: bool) -> Walk {
    let (w, h) = (shape.width as isize, shape.height as isize);
    let row = (shape.stride as usize / PIXEL) as isize;
    // Where the pixel at column x and row y is, read from the bottom up when
    // the desktop drew it that way.
    let (top, row) = if upside_down {
        ((h - 1) * row, -row)
    } else {
        (0, row)
    };
    let at = |x: isize, y: isize| top + y * row + x;
    // The upright picture's top left corner, and its two directions.
    let (start, right, down) = match transform {
        Transform::Normal => (at(0, 0), 1, row),
        Transform::_90 => (at(0, h - 1), -row, 1),
        Transform::_180 => (at(w - 1, h - 1), -1, -row),
        Transform::_270 => (at(w - 1, 0), row, -1),
        Transform::Flipped => (at(w - 1, 0), -1, row),
        Transform::Flipped90 => (at(0, 0), row, 1),
        Transform::Flipped180 => (at(0, h - 1), 1, -row),
        Transform::Flipped270 => (at(w - 1, h - 1), -row, -1),
        _ => (at(0, 0), 1, row),
    };
    let size = (shape.width as usize, shape.height as usize);
    let sideways = right.unsigned_abs() != 1;
    Walk {
        size: if sideways { (size.1, size.0) } else { size },
        start,
        right,
        down,
    }
}

/// Whether the desktop's memory is the finished picture already.
pub fn is_finished(shape: &Shape, transform: Transform, upside_down: bool) -> bool {
    matches!(colours(shape.format), Some(Colours::Ready(_)))
        && transform == Transform::Normal
        && !upside_down
}

/// Writes the finished picture into `out` without gaps between its rows, and
/// gives its size and format. `from` holds at least `shape.bytes()`.
pub fn finish(
    from: &[u8],
    shape: &Shape,
    transform: Transform,
    upside_down: bool,
    out: &mut Vec<u8>,
) -> Option<((u32, u32), PixelFormat)> {
    if !shape.is_sound() || from.len() < shape.bytes() {
        return None;
    }
    let walk = walk(shape, transform, upside_down);
    let format = match colours(shape.format)? {
        Colours::Ready(format) => {
            copy(from, walk, out, |pixel| pixel);
            format
        }
        Colours::TenBlueLow => {
            copy(from, walk, out, |pixel| eight_bits(pixel, 0, 20));
            PixelFormat::Bgrx
        }
        Colours::TenRedLow => {
            copy(from, walk, out, |pixel| eight_bits(pixel, 20, 0));
            PixelFormat::Bgrx
        }
    };
    let side = |n: usize| u32::try_from(n).ok();
    Some(((side(walk.size.0)?, side(walk.size.1)?), format))
}

/// The upper eight of ten bits a colour, blue first in memory.
fn eight_bits(pixel: [u8; PIXEL], blue: u32, red: u32) -> [u8; PIXEL] {
    let pixel = u32::from_le_bytes(pixel);
    let part = |low: u32| (pixel >> (low + 2)) as u8;
    [part(blue), part(10), part(red), 0xFF]
}

fn copy(from: &[u8], walk: Walk, out: &mut Vec<u8>, change: impl Fn([u8; PIXEL]) -> [u8; PIXEL]) {
    let (width, height) = walk.size;
    out.resize(width * height * PIXEL, 0);
    let row = width * PIXEL;
    for (block, lines) in out.chunks_mut(row * BLOCK).enumerate() {
        let top = (block * BLOCK) as isize;
        for left in (0..width).step_by(BLOCK) {
            let right = (left + BLOCK).min(width);
            for (y, line) in lines.chunks_exact_mut(row).enumerate() {
                let mut at =
                    walk.start + (top + y as isize) * walk.down + left as isize * walk.right;
                for to in line[left * PIXEL..right * PIXEL].chunks_exact_mut(PIXEL) {
                    let first = at as usize * PIXEL;
                    let mut pixel = [0; PIXEL];
                    pixel.copy_from_slice(&from[first..first + PIXEL]);
                    to.copy_from_slice(&change(pixel));
                    at += walk.right;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
