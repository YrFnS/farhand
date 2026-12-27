//! The parts of a decoded picture, checked once so that nothing after it can
//! read past an end.

use crate::lang::tr;
use farhand_platform::{Frame, PixelFormat, Pixels};

#[derive(Debug, Clone, Copy)]
pub struct PlaneBytes<'a> {
    /// Starts at the first row.
    pub bytes: &'a [u8],
    pub stride: usize,
}

/// Brightness, then colour: one plane of pairs, or two.
pub fn planes(frame: &Frame) -> Result<(PixelFormat, Vec<PlaneBytes<'_>>), String> {
    let Pixels::Cpu(pixels) = &frame.pixels else {
        return Err(tr!(
            "The decoder keeps its pictures where this window can't read them."
        ));
    };
    let (w, h) = (frame.width as usize, frame.height as usize);
    let half = (w.div_ceil(2), h.div_ceil(2));
    let shapes: &[(usize, usize)] = match pixels.format {
        PixelFormat::Nv12 => &[(w, h), (half.0 * 2, half.1)],
        PixelFormat::I420 => &[(w, h), half, half],
        PixelFormat::Bgrx | PixelFormat::Rgbx => {
            return Err(tr!(
                "The decoder made a kind of picture this window can't show."
            ));
        }
    };
    let bytes = (*pixels.bytes).as_ref();
    let planes: Option<Vec<_>> = shapes
        .iter()
        .enumerate()
        .map(|(n, (row, rows))| {
            let plane = pixels.planes.get(n)?;
            let bytes = bytes.get(plane.offset..)?;
            let needed = rows
                .checked_sub(1)?
                .checked_mul(plane.stride)?
                .checked_add(*row)?;
            // Pairs have to start at the same place in each row.
            let even = pixels.format == PixelFormat::I420 || n == 0 || plane.stride % 2 == 0;
            (plane.stride >= *row && bytes.len() >= needed && even).then_some(PlaneBytes {
                bytes,
                stride: plane.stride,
            })
        })
        .collect();
    planes
        .map(|planes| (pixels.format, planes))
        .ok_or_else(|| tr!("The decoder made a damaged picture."))
}
