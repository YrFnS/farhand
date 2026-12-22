//! Reading and writing DIBs, the pixels Windows programs keep on the
//! clipboard as CF_DIB and CF_DIBV5.

use super::image::{Image, bytes_for};

const INFO_HEADER: usize = 40;
const V5_HEADER: usize = 124;

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;

/// "sRGB" as a number: the colours are what a screen shows.
const SRGB: u32 = 0x7352_4742;
const INTENT_IMAGES: u32 = 4;

/// The start of every DIB, checked and in useful types.
struct Header {
    size: usize,
    width: u32,
    height: u32,
    /// Rows start at the bottom unless the height is negative.
    from_top: bool,
    bits: usize,
    compression: u32,
    colours: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

impl Header {
    fn read(dib: &[u8]) -> Option<Self> {
        let size = u32_at(dib, 0)? as usize;
        if size < INFO_HEADER || size > dib.len() {
            return None;
        }
        // Signed numbers, kept as their bits by the reader.
        let (width, height) = (u32_at(dib, 4)? as i32, u32_at(dib, 8)? as i32);
        let bits = usize::from(u16_at(dib, 14)?);
        let used = u32_at(dib, 32)? as usize;
        let most = if bits <= 8 { 1 << bits } else { 0 };
        let colours = match (bits, used) {
            (1 | 4 | 8, 0) => most,
            (1 | 4 | 8, _) => used.min(most),
            // A hint for old screens, but it takes up room all the same.
            (_, _) => used,
        };
        Some(Self {
            size,
            width: u32::try_from(width).ok()?,
            height: height.unsigned_abs(),
            from_top: height < 0,
            bits,
            compression: u32_at(dib, 16)?,
            colours,
        })
    }
}

/// Picks one colour out of a pixel's bits.
#[derive(Clone, Copy)]
struct Channel {
    shift: u32,
    max: u32,
}

impl Channel {
    fn new(mask: u32) -> Self {
        let shift = mask.trailing_zeros() % 32;
        Self {
            shift,
            max: mask >> shift,
        }
    }

    /// From 0 to 255, whatever the channel's own width.
    fn of(self, pixel: u32) -> u8 {
        let value = (pixel >> self.shift) & self.max;
        // Nearly every picture, and there may be millions of pixels in it.
        if matches!(self.max, 0 | 255) {
            return value as u8;
        }
        let value = u64::from(value);
        let max = u64::from(self.max);
        ((value * 255 + max / 2) / max) as u8
    }
}

/// `None` for a kind that isn't read (compressed rows), or nonsense.
pub fn read(dib: &[u8]) -> Option<Image> {
    let header = Header::read(dib)?;
    let size = bytes_for(header.width, header.height)?;
    // In the later headers the masks are fields, at the place where they
    // follow the first kind of header.
    let mask = |i: usize| u32_at(dib, INFO_HEADER + i * 4);
    let masked = matches!(header.compression, BI_BITFIELDS | BI_ALPHABITFIELDS);
    let masks = match (header.compression, header.bits) {
        (BI_RGB, 1 | 4 | 8 | 24) => [0; 4],
        (BI_RGB, 16) => [0x7C00, 0x03E0, 0x001F, 0],
        (BI_RGB, 32) => [0x00FF_0000, 0xFF00, 0xFF, 0],
        (BI_BITFIELDS | BI_ALPHABITFIELDS, 16 | 32) => {
            let named = header.size >= INFO_HEADER + 16 || header.compression == BI_ALPHABITFIELDS;
            let solid = if named { mask(3)? } else { 0 };
            [mask(0)?, mask(1)?, mask(2)?, solid]
        }
        (_, _) => return None,
    };
    let after = match header.compression {
        BI_BITFIELDS if header.size == INFO_HEADER => 12,
        BI_ALPHABITFIELDS if header.size == INFO_HEADER => 16,
        _ => 0,
    };
    let palette = header.size + after;
    let start = palette.checked_add(header.colours.checked_mul(4)?)?;
    // Rows are filled up to whole groups of four bytes.
    let stride = (header.width as usize * header.bits).div_ceil(32) * 4;
    let rows = dib.get(start..)?.get(..stride * header.height as usize)?;

    let [red, green, blue, solid] = masks.map(Channel::new);
    let transparent = masked && solid.max != 0;
    let mut rgba = Vec::with_capacity(size);
    for y in 0..header.height as usize {
        let line = if header.from_top {
            y
        } else {
            header.height as usize - 1 - y
        };
        let row = &rows[line * stride..][..stride];
        for x in 0..header.width as usize {
            let pixel = match header.bits {
                24 => {
                    let [b, g, r] = [row[x * 3], row[x * 3 + 1], row[x * 3 + 2]];
                    [r, g, b, 255]
                }
                16 | 32 => {
                    let bits = if header.bits == 16 {
                        u32::from(u16_at(row, x * 2)?)
                    } else {
                        u32_at(row, x * 4)?
                    };
                    let a = if transparent { solid.of(bits) } else { 255 };
                    [red.of(bits), green.of(bits), blue.of(bits), a]
                }
                bits => {
                    let shift = 8 - bits - (x * bits) % 8;
                    let index = usize::from(row[x * bits / 8] >> shift) & ((1 << bits) - 1);
                    let colour = u32_at(dib, palette + index.min(header.colours - 1) * 4)?;
                    let [b, g, r, _] = colour.to_le_bytes();
                    [r, g, b, 255]
                }
            };
            rgba.extend(pixel);
        }
    }
    // Programs that say there is transparency and then leave it at zero mean
    // a solid picture, not an invisible one.
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    if transparent && pixels.iter().all(|pixel| pixel[3] == 0) {
        pixels.iter_mut().for_each(|pixel| pixel[3] = 255);
    }
    Some(Image {
        width: header.width,
        height: header.height,
        rgba,
    })
}

/// A CF_DIBV5, from which Windows makes the older kinds itself for programs
/// that ask for them.
pub fn write(image: &Image) -> Vec<u8> {
    let mut dib = Vec::with_capacity(V5_HEADER + image.rgba.len());
    let mut put = |value: u32| dib.extend(value.to_le_bytes());
    put(V5_HEADER as u32);
    put(image.width);
    put(image.height);
    // One plane, and 32 bits a pixel in the upper half.
    put(1 | 32 << 16);
    put(BI_BITFIELDS);
    put(image.rgba.len() as u32);
    // The size on paper and the number of colours: not said.
    (0..4).for_each(|_| put(0));
    [0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000]
        .into_iter()
        .for_each(&mut put);
    put(SRGB);
    // Where the colours lie, which sRGB answers: nine numbers and three.
    (0..12).for_each(|_| put(0));
    put(INTENT_IMAGES);
    (0..3).for_each(|_| put(0));
    debug_assert_eq!(dib.len(), V5_HEADER);
    let (pixels, _) = image.rgba.as_chunks::<4>();
    for row in pixels.chunks_exact(image.width as usize).rev() {
        dib.extend(row.iter().flat_map(|[r, g, b, a]| [*b, *g, *r, *a]));
    }
    dib
}

#[cfg(test)]
#[path = "dib_tests.rs"]
mod tests;
