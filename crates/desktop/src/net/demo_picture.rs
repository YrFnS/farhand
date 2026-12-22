//! A moving test picture: corners in four colours show that nothing is cut
//! off, a grid shows scaling, and a cross shows where the pointer landed.

use std::sync::Arc;
use std::time::Instant;

use farhand_platform::{CpuPixels, Decoder, Error, Frame, PixelFormat, Pixels, Plane, Result};
use farhand_proto::VideoParams;

/// What a pretend packet holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawing {
    pub seconds: f32,
    /// From 0 to 1.
    pub pointer: (f32, f32),
    pub size: (u32, u32),
}

impl Drawing {
    pub fn to_bytes(self) -> Vec<u8> {
        [
            self.seconds.to_le_bytes(),
            self.pointer.0.to_le_bytes(),
            self.pointer.1.to_le_bytes(),
            self.size.0.to_le_bytes(),
            self.size.1.to_le_bytes(),
        ]
        .concat()
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let part = |n: usize| bytes.get(n * 4..n * 4 + 4)?.try_into().ok();
        Some(Self {
            seconds: f32::from_le_bytes(part(0)?),
            pointer: (f32::from_le_bytes(part(1)?), f32::from_le_bytes(part(2)?)),
            size: (u32::from_le_bytes(part(3)?), u32::from_le_bytes(part(4)?)),
        })
    }
}

/// Stands in for a real decoder.
#[derive(Default)]
pub struct TestDecoder {
    still: Option<Canvas>,
}

#[derive(Clone)]
struct Canvas {
    w: usize,
    h: usize,
    bytes: Vec<u8>,
}

/// Brightness and the two colours, limited range.
type Yuv = (u8, u8, u8);
const CORNERS: [Yuv; 4] = [
    (63, 102, 240),
    (173, 42, 26),
    (32, 240, 118),
    (219, 16, 138),
];

impl Canvas {
    /// Even places and sizes.
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, (luma, u, v): Yuv) {
        let (x, y) = (x.min(self.w) & !1, y.min(self.h) & !1);
        let (right, bottom) = ((x + w).min(self.w) & !1, (y + h).min(self.h) & !1);
        for row in y..bottom {
            self.bytes[row * self.w + x..row * self.w + right].fill(luma);
        }
        let colours = self.w * self.h;
        for row in y / 2..bottom / 2 {
            let line = colours + row * self.w;
            for pair in self.bytes[line + x..line + right].chunks_exact_mut(2) {
                pair.copy_from_slice(&[u, v]);
            }
        }
    }

    fn still(w: usize, h: usize) -> Self {
        let mut canvas = Self {
            w,
            h,
            bytes: vec![128; w * h * 3 / 2],
        };
        for y in 0..h {
            let luma = 40 + (y * 60 / h) as u8;
            canvas.bytes[y * w..(y + 1) * w].fill(luma);
        }
        for x in (0..w).step_by(120) {
            canvas.fill(x, 0, 2, h, (96, 128, 128));
        }
        for y in (0..h).step_by(120) {
            canvas.fill(0, y, w, 2, (96, 128, 128));
        }
        let c = 80;
        canvas.fill(0, 0, c, c, CORNERS[0]);
        canvas.fill(w - c, 0, c, c, CORNERS[1]);
        canvas.fill(0, h - c, c, c, CORNERS[2]);
        canvas.fill(w - c, h - c, c, c, CORNERS[3]);
        canvas
    }
}

impl Decoder for TestDecoder {
    fn configure(&mut self, _params: &VideoParams) -> Result<()> {
        self.still = None;
        Ok(())
    }

    fn decode(&mut self, picture: &[u8]) -> Result<Option<Frame>> {
        let drawing = Drawing::from_bytes(picture)
            .ok_or_else(|| Error::Failed("the picture is damaged".into()))?;
        let (w, h) = (drawing.size.0 as usize, drawing.size.1 as usize);
        let still = self
            .still
            .take_if(|still| (still.w, still.h) == (w, h))
            .unwrap_or_else(|| Canvas::still(w, h));
        let mut canvas = still.clone();
        self.still = Some(still);

        let side = 160;
        let turn = drawing.seconds * 1.2;
        let x = (turn.sin() * 0.5 + 0.5) * (w - side) as f32;
        let y = ((turn * 0.7).cos() * 0.5 + 0.5) * (h - side) as f32;
        canvas.fill(x as usize, y as usize, side, side, (180, 100, 80));
        let (px, py) = (
            (drawing.pointer.0 * w as f32) as usize,
            (drawing.pointer.1 * h as f32) as usize,
        );
        canvas.fill(
            px.saturating_sub(24),
            py.saturating_sub(2),
            48,
            4,
            (235, 128, 128),
        );
        canvas.fill(
            px.saturating_sub(2),
            py.saturating_sub(24),
            4,
            48,
            (235, 128, 128),
        );

        Ok(Some(Frame {
            captured: Instant::now(),
            width: drawing.size.0,
            height: drawing.size.1,
            pixels: Pixels::Cpu(CpuPixels {
                format: PixelFormat::Nv12,
                planes: vec![
                    Plane {
                        offset: 0,
                        stride: w,
                    },
                    Plane {
                        offset: w * h,
                        stride: w,
                    },
                ],
                bytes: Arc::new(canvas.bytes),
            }),
        }))
    }
}
