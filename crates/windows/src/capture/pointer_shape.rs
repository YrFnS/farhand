//! The mouse pointer's picture, which Windows keeps apart from the screen's
//! and hands out in three kinds. All three come down to the same two steps
//! for each pixel: lay a colour over the screen, then flip some bits of the
//! result. Flipping is how a text pointer stays visible on any colour.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Two pictures of one bit a pixel, one above the other.
    Monochrome,
    /// Blue, green, red and how much of it covers the screen.
    Colour,
    /// The same, but the fourth byte says to replace the screen's colour (0)
    /// or to flip its bits (255).
    MaskedColour,
}

/// Both pictures have four bytes a pixel, blue first, and no gaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    /// The fourth byte says how much it covers.
    pub over: Vec<u8>,
    /// Bits to flip after that. The fourth byte means nothing.
    pub flip: Vec<u8>,
}

/// Far beyond any pointer, even at the largest size in the settings.
const MAX_SIDE: u32 = 4096;

impl Shape {
    /// `None` when the numbers don't fit the bytes.
    pub fn read(kind: Kind, width: u32, height: u32, pitch: u32, bytes: &[u8]) -> Option<Self> {
        let rows = height;
        let (height, needed) = match kind {
            Kind::Monochrome => (height / 2, width.div_ceil(8)),
            Kind::Colour | Kind::MaskedColour => (height, width.checked_mul(4)?),
        };
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || pitch < needed {
            return None;
        }
        if bytes.len() < pitch as usize * rows as usize {
            return None;
        }
        let size = width as usize * height as usize * 4;
        let (mut over, mut flip) = (Vec::with_capacity(size), Vec::with_capacity(size));
        for y in 0..height as usize {
            for x in 0..width as usize {
                let (laid, flipped) = match kind {
                    Kind::Monochrome => {
                        let bit =
                            |y: usize| bytes[y * pitch as usize + x / 8] & (0x80 >> (x % 8)) != 0;
                        // The screen is masked with the first picture and
                        // then flipped with the second.
                        let (keep, invert) = (bit(y), bit(y + height as usize));
                        let cover = if keep { 0 } else { 255 };
                        ([0, 0, 0, cover], [if invert { 255 } else { 0 }; 4])
                    }
                    Kind::Colour => (pixel(bytes, pitch, x, y), [0; 4]),
                    Kind::MaskedColour => {
                        let [b, g, r, mask] = pixel(bytes, pitch, x, y);
                        if mask == 0 {
                            ([b, g, r, 255], [0; 4])
                        } else {
                            ([0; 4], [b, g, r, 0])
                        }
                    }
                };
                over.extend(laid);
                flip.extend(flipped);
            }
        }
        Some(Self {
            width,
            height,
            over,
            flip,
        })
    }
}

fn pixel(bytes: &[u8], pitch: u32, x: usize, y: usize) -> [u8; 4] {
    let at = y * pitch as usize + x * 4;
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

/// What the graphics card must make of one pixel: the shader's own sum, for
/// the tests to hold it against.
#[cfg(test)]
pub fn laid_over(screen: [u8; 3], over: [u8; 4], flip: [u8; 4]) -> [u8; 3] {
    std::array::from_fn(|i| {
        let cover = f32::from(over[3]) / 255.0;
        let mixed = f32::from(screen[i]) * (1.0 - cover) + f32::from(over[i]) * cover;
        mixed.round() as u8 ^ flip[i]
    })
}

#[cfg(test)]
#[path = "pointer_shape_tests.rs"]
mod tests;
