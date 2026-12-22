//! The pairing code: drawing it, and finding it in a camera's picture.

use qrcode::{Color, EcLevel, QrCode};
use rqrr::PreparedImage;

/// More pixels than this along the longer side rarely help and always take
/// longer, so a larger picture is first tried at half its size or less.
const ENOUGH: usize = 1920;

/// The brightness plane of a picture, one byte a pixel.
#[derive(Clone, Copy)]
pub struct Luma<'a> {
    bytes: &'a [u8],
    width: usize,
    height: usize,
    stride: usize,
}

impl<'a> Luma<'a> {
    /// `None` when the bytes don't hold such a picture.
    pub fn new(bytes: &'a [u8], width: usize, height: usize, stride: usize) -> Option<Self> {
        // The last row of a camera's plane often ends at its last pixel.
        let needed = stride
            .checked_mul(height.checked_sub(1)?)?
            .checked_add(width)?;
        (width > 0 && stride >= width && bytes.len() >= needed).then_some(Self {
            bytes,
            width,
            height,
            stride,
        })
    }

    /// The text of the first code that can be read.
    pub fn read(&self) -> Option<String> {
        let step = self.width.max(self.height).div_ceil(ENOUGH);
        let text = self.read_every(step);
        if text.is_some() || step == 1 {
            return text;
        }
        // Perhaps the code is only too small at that size.
        self.read_every(1)
    }

    /// Looks at squares of `step` pixels.
    fn read_every(&self, step: usize) -> Option<String> {
        let (width, height) = (self.width / step, self.height / step);
        if width == 0 || height == 0 {
            return None;
        }
        let mut picture =
            PreparedImage::prepare_from_greyscale(width, height, |x, y| self.average(x, y, step));
        picture
            .detect_grids()
            .iter()
            .find_map(|code| code.decode().ok().map(|(_, text)| text))
    }

    fn average(&self, x: usize, y: usize, step: usize) -> u8 {
        let mut sum = 0;
        for row in 0..step {
            let start = (y * step + row) * self.stride + x * step;
            let pixels = &self.bytes[start..start + step];
            sum += pixels
                .iter()
                .map(|&pixel| usize::from(pixel))
                .sum::<usize>();
        }
        u8::try_from(sum / (step * step)).unwrap_or(u8::MAX)
    }
}

/// Rows of dark (true) and light squares, without a border. `None` when the
/// text doesn't fit into a code.
pub fn draw(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    let side = code.width();
    let dark: Vec<bool> = code
        .into_colors()
        .into_iter()
        .map(|color| color == Color::Dark)
        .collect();
    Some(dark.chunks(side).map(<[bool]>::to_vec).collect())
}

#[cfg(test)]
#[path = "qr_tests.rs"]
mod tests;
