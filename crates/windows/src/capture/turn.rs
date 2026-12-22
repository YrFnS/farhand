//! A turned screen. Windows hands its picture out the way the panel scans
//! it, not the way people see it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    None,
    /// Clockwise by a quarter, from what Windows hands out to what is seen.
    Quarter,
    Half,
    ThreeQuarters,
}

/// Where a pixel comes from: `[a, b, c]` stands for `a * x + b * y + c`.
/// The last number only fills the row for the graphics card.
pub type Row = [i32; 4];

impl Turn {
    /// The size as seen of a picture handed out at `(width, height)`.
    pub fn seen(self, (width, height): (u32, u32)) -> (u32, u32) {
        match self {
            Self::None | Self::Half => (width, height),
            Self::Quarter | Self::ThreeQuarters => (height, width),
        }
    }

    /// For each pixel as seen, on a picture of `(width, height)` as seen, the
    /// column and the row in what Windows handed out.
    pub fn rows(self, (width, height): (u32, u32)) -> [Row; 2] {
        // Sizes of a texture, 16384 at most.
        let (right, bottom) = (width as i32 - 1, height as i32 - 1);
        match self {
            Self::None => [[1, 0, 0, 0], [0, 1, 0, 0]],
            Self::Quarter => [[0, 1, 0, 0], [-1, 0, right, 0]],
            Self::Half => [[-1, 0, right, 0], [0, -1, bottom, 0]],
            Self::ThreeQuarters => [[0, -1, bottom, 0], [1, 0, 0, 0]],
        }
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
