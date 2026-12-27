//! Lifts the pointer off a picture of the screen, with the help of a second
//! picture that leaves it out.
//!
//! One look can't tell a grey pointer from a black one that is half see
//! through, nor a white edge on a white page from no edge. Where two answers
//! fit, this takes the one that nearly all pointers are drawn with: black and
//! white, see through at the edges, with a line around them that shows on
//! any ground.

use farhand_proto::PointerPicture;

const PIXEL: usize = 4;
/// What a graphics card rounds one way and then the other.
const SAME: u8 = 2;
/// How far a pixel may be from what a known pointer would make there. One was
/// lifted from another ground, so it is a guess.
const CLOSE: u8 = 24;
/// Ground that a line in the same colour could hide on.
const BRIGHT: u8 = 0xF0;
const DARK: u8 = 0x10;

/// The same part of a screen twice. Red, green, blue and one more byte, row
/// after row without gaps.
#[derive(Clone, Copy)]
pub struct Pair<'a> {
    pub with: &'a [u8],
    pub without: &'a [u8],
    pub size: (usize, usize),
    /// Where the pointer points.
    pub hot: (usize, usize),
}

/// A pointer, by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lifted {
    pub size: (usize, usize),
    pub hot: (usize, usize),
    /// Red, green, blue and how solid it is.
    pub rgba: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    Nothing,
    /// The one that was known already.
    Known,
    New(Lifted),
    /// Cut off, or something else changed between the two pictures.
    Unclear,
}

pub fn look(pair: &Pair<'_>, known: Option<&Lifted>) -> Seen {
    let Some(area) = area(pair) else {
        return Seen::Nothing;
    };
    if known.is_some_and(|known| fits(pair, known)) {
        return Seen::Known;
    }
    let (left, top, right, bottom) = area;
    let cut = left == 0 || top == 0 || right == pair.size.0 || bottom == pair.size.1;
    // It is drawn around the place it points to.
    let apart = |low: usize, high: usize, hot: usize| hot + 2 < low || hot > high + 2;
    if cut || apart(left, right, pair.hot.0) || apart(top, bottom, pair.hot.1) {
        return Seen::Unclear;
    }
    Seen::New(lift(pair, area))
}

fn pixel(bytes: &[u8], at: usize) -> [u8; 3] {
    let at = at * PIXEL;
    [bytes[at], bytes[at + 1], bytes[at + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], most: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= most)
}

impl Pair<'_> {
    fn differs(&self, x: usize, y: usize) -> bool {
        let at = y * self.size.0 + x;
        !near(pixel(self.with, at), pixel(self.without, at), SAME)
    }
}

/// Left, top, and one past the right and the bottom of all that differs.
fn area(pair: &Pair<'_>) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = pair.size;
    let mut area = None;
    for y in 0..height {
        for x in (0..width).filter(|&x| pair.differs(x, y)) {
            let (left, top, right, bottom) = area.unwrap_or((x, y, x, y));
            area = Some((left.min(x), top, right.max(x + 1), bottom.max(y + 1)));
        }
    }
    area
}

/// Whether the known pointer in this place makes this very picture.
fn fits(pair: &Pair<'_>, known: &Lifted) -> bool {
    let (width, height) = pair.size;
    let mut wrong = 0;
    for y in 0..height {
        for x in 0..width {
            let at = y * width + x;
            let ground = pixel(pair.without, at);
            let over = (x + known.hot.0)
                .checked_sub(pair.hot.0)
                .zip((y + known.hot.1).checked_sub(pair.hot.1))
                .filter(|(x, y)| *x < known.size.0 && *y < known.size.1);
            let made = over.map_or(ground, |(x, y)| {
                let at = (y * known.size.0 + x) * PIXEL;
                let solid = u16::from(known.rgba[at + 3]);
                std::array::from_fn(|part| {
                    let own = u16::from(known.rgba[at + part]) * solid;
                    ((own + u16::from(ground[part]) * (255 - solid)) / 255) as u8
                })
            });
            wrong += usize::from(!near(made, pixel(pair.with, at), CLOSE));
        }
    }
    // The pointer may be drawn between two pixels.
    wrong * 50 <= known.size.0 * known.size.1
}

fn lift(pair: &Pair<'_>, (left, top, right, bottom): (usize, usize, usize, usize)) -> Lifted {
    // One more on each side for a line that the ground hides. `look` leaves
    // out what touches the picture's edge, so there is room.
    let (left, top) = (left.min(pair.hot.0 + 1) - 1, top.min(pair.hot.1 + 1) - 1);
    let (right, bottom) = (right.max(pair.hot.0) + 1, bottom.max(pair.hot.1) + 1);
    let size = (right - left, bottom - top);
    let differs = |x: usize, y: usize| pair.differs(left + x, top + y);
    let around = outside(size, differs);
    let mut places = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
    // A pointer has a line around it in one of two colours, and is filled
    // with the other. What the ground hides inside isn't missing outside.
    let filled = places.any(|(x, y)| !differs(x, y) && !around[y * size.0 + x]);
    let mut rgba = vec![0; size.0 * size.1 * PIXEL];
    for y in 0..size.1 {
        for x in 0..size.0 {
            let at = (top + y) * pair.size.0 + left + x;
            let (with, ground) = (pixel(pair.with, at), pixel(pair.without, at));
            let made = if differs(x, y) {
                parted(with, ground)
            } else if !around[y * size.0 + x]
                || (!filled && hides_a_line(pair, (left + x, top + y)))
            {
                [ground[0], ground[1], ground[2], 0xFF]
            } else {
                continue;
            };
            rgba[(y * size.0 + x) * PIXEL..][..PIXEL].copy_from_slice(&made);
        }
    }
    Lifted {
        size,
        hot: (pair.hot.0 - left, pair.hot.1 - top),
        rgba,
    }
}

/// The least solid colour that makes `with` out of `ground`.
fn parted(with: [u8; 3], ground: [u8; 3]) -> [u8; PIXEL] {
    let solid = with.iter().zip(ground).map(|(&with, ground)| {
        let (change, room) = if with < ground {
            (ground - with, ground)
        } else {
            (with - ground, 255 - ground)
        };
        if change == 0 {
            0
        } else {
            (u32::from(change) * 255).div_ceil(u32::from(room))
        }
    });
    let solid = solid.max().unwrap_or(0).clamp(1, 255);
    let mut made = [0, 0, 0, solid as u8];
    for part in 0..3 {
        let own = u32::from(with[part]) * 255;
        let through = u32::from(ground[part]) * (255 - solid);
        made[part] = (own.saturating_sub(through) / solid).min(255) as u8;
    }
    made
}

/// What can be reached from the edge without crossing the pointer. The rest
/// is a part of it that has the ground's colour.
fn outside(size: (usize, usize), differs: impl Fn(usize, usize) -> bool) -> Vec<bool> {
    let (width, height) = size;
    let mut reached = vec![false; width * height];
    let mut next: Vec<(usize, usize)> = Vec::new();
    let edge = |x: usize, y: usize| x == 0 || y == 0 || x + 1 == width || y + 1 == height;
    for y in 0..height {
        next.extend((0..width).filter(|&x| edge(x, y)).map(|x| (x, y)));
    }
    while let Some((x, y)) = next.pop() {
        if x >= width || y >= height || reached[y * width + x] || differs(x, y) {
            continue;
        }
        reached[y * width + x] = true;
        next.extend([(x + 1, y), (x, y + 1)]);
        next.extend(x.checked_sub(1).map(|x| (x, y)));
        next.extend(y.checked_sub(1).map(|y| (x, y)));
    }
    reached
}

/// Whether this is bright or dark ground right beside a part of the pointer
/// that is the opposite.
fn hides_a_line(pair: &Pair<'_>, (x, y): (usize, usize)) -> bool {
    let (width, height) = pair.size;
    let ground = pixel(pair.without, y * width + x);
    let bright = ground.iter().all(|&part| part >= BRIGHT);
    let dark = ground.iter().all(|&part| part <= DARK);
    if !bright && !dark {
        return false;
    }
    let beside = (y.saturating_sub(1)..(y + 2).min(height))
        .flat_map(|y| (x.saturating_sub(1)..(x + 2).min(width)).map(move |x| (x, y)));
    beside.into_iter().any(|(x, y)| {
        let with = pixel(pair.with, y * width + x);
        let opposite = |part: &u8| if bright { *part <= 0x40 } else { *part >= 0xC0 };
        pair.differs(x, y) && with.iter().all(opposite)
    })
}

impl Lifted {
    /// For the wire. `scale` is the screen's, in percent. `None` for one that
    /// is too large to be a pointer.
    pub fn picture(&self, scale: u16) -> Option<PointerPicture> {
        let most = usize::from(PointerPicture::MOST);
        if self.size.0 > most || self.size.1 > most {
            // A second time it would be larger than any pointer.
            return (scale >= 200).then(|| self.halved())?.picture(scale / 2);
        }
        let side = |n: usize| u8::try_from(n).ok();
        let picture = PointerPicture {
            width: side(self.size.0)?,
            height: side(self.size.1)?,
            hot: (side(self.hot.0)?, side(self.hot.1)?),
            scale,
            rgba: self.rgba.clone(),
        };
        picture.is_sound().then_some(picture)
    }

    /// Half as large, each pixel from four.
    fn halved(&self) -> Self {
        let size = (self.size.0.div_ceil(2), self.size.1.div_ceil(2));
        let mut rgba = Vec::with_capacity(size.0 * size.1 * PIXEL);
        for (y, x) in (0..size.1).flat_map(|y| (0..size.0).map(move |x| (y, x))) {
            let mut sums = [0_u32; PIXEL];
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| (2 * x + a, 2 * y + b)) {
                if x < self.size.0 && y < self.size.1 {
                    let from = &self.rgba[(y * self.size.0 + x) * PIXEL..][..PIXEL];
                    let solid = u32::from(from[3]);
                    for part in 0..3 {
                        sums[part] += u32::from(from[part]) * solid;
                    }
                    sums[3] += solid;
                }
            }
            let solid = sums[3].max(1);
            rgba.extend([sums[0] / solid, sums[1] / solid, sums[2] / solid].map(|n| n as u8));
            rgba.push((sums[3] / 4) as u8);
        }
        let hot = (self.hot.0 / 2, self.hot.1 / 2);
        Self { size, hot, rgba }
    }
}

#[cfg(test)]
#[path = "lift_tests.rs"]
mod tests;
