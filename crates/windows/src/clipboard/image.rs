//! Pictures go between devices as PNG files. Windows programs want them, and
//! give them, as "DIBs": a header and rows of raw pixels.

use std::io::Cursor;

/// Checked before memory is set aside. More than any screen, and 256 MB.
const MAX_PIXELS: usize = 1 << 26;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and how solid it is, from the top row down.
    pub rgba: Vec<u8>,
}

/// How many bytes `width` by `height` pixels are, if that isn't too many.
pub fn bytes_for(width: u32, height: u32) -> Option<usize> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    (pixels > 0 && pixels <= MAX_PIXELS).then_some(pixels * 4)
}

impl Image {
    /// `None` for what isn't a PNG file, or is too large.
    pub fn from_png(png: &[u8]) -> Option<Self> {
        let mut decoder = png::Decoder::new(Cursor::new(png));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let (width, height) = reader.info().size();
        let size = bytes_for(width, height)?;
        // At most the four channels of `size`, or fewer.
        let mut pixels = vec![0; reader.output_buffer_size().filter(|n| *n <= size)?];
        let frame = reader.next_frame(&mut pixels).ok()?;
        pixels.truncate(frame.buffer_size());
        let rgba = match frame.color_type {
            png::ColorType::Rgba => pixels,
            png::ColorType::Rgb => {
                let (pixels, _) = pixels.as_chunks::<3>();
                pixels
                    .iter()
                    .flat_map(|[r, g, b]| [*r, *g, *b, 255])
                    .collect()
            }
            png::ColorType::GrayscaleAlpha => {
                let (pixels, _) = pixels.as_chunks::<2>();
                pixels.iter().flat_map(|[l, a]| [*l, *l, *l, *a]).collect()
            }
            png::ColorType::Grayscale => pixels.iter().flat_map(|l| [*l, *l, *l, 255]).collect(),
            // The transformation above has turned these into colours.
            png::ColorType::Indexed => return None,
        };
        (rgba.len() == size).then_some(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, self.width, self.height);
        encoder.set_depth(png::BitDepth::Eight);
        // Someone waits to paste it.
        encoder.set_compression(png::Compression::Fast);
        let (pixels, _) = self.rgba.as_chunks::<4>();
        let solid = pixels.iter().all(|pixel| pixel[3] == 255);
        encoder.set_color(if solid {
            png::ColorType::Rgb
        } else {
            png::ColorType::Rgba
        });
        let mut writer = encoder.write_header().ok()?;
        if solid {
            let rgb: Vec<u8> = pixels
                .iter()
                .flat_map(|[r, g, b, _]| [*r, *g, *b])
                .collect();
            writer.write_image_data(&rgb).ok()?;
        } else {
            writer.write_image_data(&self.rgba).ok()?;
        }
        writer.finish().ok()?;
        Some(png)
    }
}

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;
