//! One row of the window at a time: from the picture's brightness and colour
//! to what the window shows. Written in short loops over plain numbers, which
//! the compiler turns into steps of many pixels at once.

use farhand_platform::{Frame, PixelFormat};

use super::paint::Place;
use super::planes::{PlaneBytes, planes};

/// Which place in the picture a window pixel shows along one side: the first
/// of two neighbours, and how much of the second, out of 256.
type Spot = (usize, u16);

/// One side of the window: `start` pixels without a picture, one for each of
/// `spots`, and then none again.
struct Side {
    start: usize,
    spots: Vec<Spot>,
    /// Each window pixel is one of the picture's.
    same: bool,
}

fn side(start: f32, size: f32, window: u32, picture: u32) -> Side {
    let last = picture.saturating_sub(1) as f32;
    let mut first = 0;
    let mut spots = Vec::with_capacity(window as usize);
    for n in 0..window {
        let part = (n as f32 + 0.5 - start) / size;
        if (0.0..1.0).contains(&part) {
            let place = (part * picture as f32 - 0.5).clamp(0.0, last);
            // At a picture's own size what is left is only rounding.
            let place = if size == picture as f32 {
                place.round()
            } else {
                place
            };
            spots.push((place as usize, (place.fract() * 256.0) as u16));
        } else if spots.is_empty() {
            first = n as usize + 1;
        }
    }
    let same = size == picture as f32 && start.fract() == 0.0;
    Side {
        start: first,
        spots,
        same,
    }
}

/// Room to work in, one for each thread.
#[derive(Default)]
pub struct Room {
    mixed: Vec<u8>,
    light: Vec<u8>,
    blue: Vec<u8>,
    red: Vec<u8>,
}

pub struct Picture<'a> {
    format: PixelFormat,
    planes: Vec<PlaneBytes<'a>>,
    /// Of the picture.
    width: usize,
    columns: Side,
    rows: Side,
}

impl<'a> Picture<'a> {
    pub fn new(frame: &'a Frame, place: Place) -> Result<Self, String> {
        let (format, planes) = planes(frame)?;
        let at = place.picture;
        Ok(Self {
            format,
            planes,
            width: frame.width as usize,
            columns: side(at.x, at.w, place.window.0, frame.width),
            rows: side(at.y, at.h, place.window.1, frame.height),
        })
    }

    pub fn row(&self, y: usize, room: &mut Room, out: &mut [u32]) {
        let spot = y
            .checked_sub(self.rows.start)
            .and_then(|y| self.rows.spots.get(y));
        let (Some(&(top, down)), columns) = (spot, &self.columns) else {
            out.fill(0);
            return;
        };
        let count = columns.spots.len();
        let (before, rest) = out.split_at_mut(columns.start.min(out.len()));
        let (out, after) = rest.split_at_mut(count);
        before.fill(0);
        after.fill(0);

        let luma = &self.planes[0];
        let line = |row: usize| &luma.bytes[row * luma.stride..][..self.width];
        let source = if down == 0 {
            line(top)
        } else {
            mix_rows(line(top), line(top + 1), down, &mut room.mixed);
            &room.mixed
        };
        let first = columns.spots.first().map_or(0, |spot| spot.0);
        let light = if columns.same {
            &source[first..first + count]
        } else {
            room.light.clear();
            room.light
                .extend(columns.spots.iter().map(|&(left, right)| {
                    let next = source[left + usize::from(right > 0)];
                    let sum = u32::from(source[left]) * u32::from(256 - right)
                        + u32::from(next) * u32::from(right);
                    (sum >> 8) as u8
                }));
            &room.light
        };
        let place = (top / 2, first);
        self.colours(place, count, &mut room.blue, &mut room.red);
        convert(light, &room.blue, &room.red, out);
    }

    /// The colour of each window pixel is that of the nearest place.
    fn colours(
        &self,
        (row, first): (usize, usize),
        count: usize,
        blue: &mut Vec<u8>,
        red: &mut Vec<u8>,
    ) {
        blue.resize(count, 0);
        red.resize(count, 0);
        let line = |plane: &PlaneBytes<'a>| -> &'a [u8] { &plane.bytes[row * plane.stride..] };
        // An odd place to start from isn't worth a loop of its own.
        let pairs = self.columns.same && first.is_multiple_of(2);
        let from = first / 2;
        let one = line(&self.planes[1]);
        if self.format == PixelFormat::I420 {
            let two = line(&self.planes[2]);
            if pairs {
                double(one[from..].iter().copied(), blue);
                double(two[from..].iter().copied(), red);
            } else {
                pick(&self.columns.spots, blue, |at| one[at]);
                pick(&self.columns.spots, red, |at| two[at]);
            }
        } else if pairs {
            let both = one[from * 2..].as_chunks::<2>().0;
            double(both.iter().map(|both| both[0]), blue);
            double(both.iter().map(|both| both[1]), red);
        } else {
            pick(&self.columns.spots, blue, |at| one[at * 2]);
            pick(&self.columns.spots, red, |at| one[at * 2 + 1]);
        }
    }
}

/// Each colour is for two pixels.
fn double(mut from: impl Iterator<Item = u8>, to: &mut [u8]) {
    let (pairs, last) = to.as_chunks_mut::<2>();
    for (pair, from) in pairs.iter_mut().zip(&mut from) {
        *pair = [from; 2];
    }
    if let (Some(last), Some(from)) = (last.first_mut(), from.next()) {
        *last = from;
    }
}

fn pick(spots: &[Spot], to: &mut [u8], colour: impl Fn(usize) -> u8) {
    for (to, spot) in to.iter_mut().zip(spots) {
        *to = colour(spot.0 / 2);
    }
}

/// So much of the lower row, out of 256, and the rest of the upper.
fn mix_rows(upper: &[u8], lower: &[u8], down: u16, to: &mut Vec<u8>) {
    to.resize(upper.len(), 0);
    let rest = 256 - down;
    for ((to, upper), lower) in to.iter_mut().zip(upper).zip(lower) {
        *to = ((u16::from(*upper) * rest + u16::from(*lower) * down) >> 8) as u8;
    }
}

/// BT.709, limited range, to 0x00RRGGBB. In 16-bit steps, which processors
/// do many of at once: a product's upper half is what counts.
fn convert(light: &[u8], blue: &[u8], red: &[u8], out: &mut [u32]) {
    fn times(value: i16, factor: i16) -> i16 {
        ((i32::from(value) * i32::from(factor)) >> 16) as i16
    }
    fn part(value: i16) -> u32 {
        // Four bits below one are left.
        ((value + 8) >> 4).clamp(0, 255) as u32
    }
    let colours = light.iter().zip(blue.iter().zip(red));
    for (out, (light, (blue, red))) in out.iter_mut().zip(colours) {
        // 1.1644 times.
        let light = times((i16::from(*light) - 16) << 6, 19_077);
        let blue = (i16::from(*blue) - 128) << 7;
        let red = (i16::from(*red) - 128) << 7;
        // 1.7927, 0.2132, 0.5329 and 2.1124 times.
        let r = part(light + times(red, 14_686));
        let g = part(light - times(blue, 1_747) - times(red, 4_366));
        let b = part(light + times(blue, 17_305));
        *out = r << 16 | g << 8 | b;
    }
}

/// Puts one row of the overlay over one of the window.
pub fn blend(out: &mut [u32], over: &[u8]) {
    for (out, over) in out.iter_mut().zip(over.as_chunks::<4>().0) {
        let rest = 255 - u32::from(over[3]);
        if rest == 255 {
            continue;
        }
        let part = |shift: u32, over: u8| {
            let under = *out >> shift & 0xFF;
            ((under * rest + 127) / 255 + u32::from(over)).min(255) << shift
        };
        *out = part(16, over[0]) | part(8, over[1]) | part(0, over[2]);
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
