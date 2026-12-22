//! Places on the desktop. Windows lays all screens out on one plane, in
//! pixels, with the main screen's top left corner at 0, 0, so a screen to
//! the left of it has places below zero.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The number Windows takes for the far edge of the desktop.
const FULL: i64 = 65_536;

/// Forgives a fraction that lost a little on its way through an `f32`, and
/// would otherwise land on the pixel before the one it was made from.
const SLACK: f64 = 1.0 / 256.0;

impl Rect {
    /// The pixel under a place given as fractions of this screen. Both edges
    /// belong to it: 1 is the last pixel. `None` for what isn't a number.
    pub fn pixel(&self, x: f32, y: f32) -> Option<(i32, i32)> {
        let along = |at: f32, start: i32, size: i32| {
            if !at.is_finite() || size <= 0 {
                return None;
            }
            let pixel = (f64::from(at) * f64::from(size) + SLACK).floor();
            Some(start + (pixel as i32).clamp(0, size - 1))
        };
        Some((
            along(x, self.x, self.width)?,
            along(y, self.y, self.height)?,
        ))
    }

    /// The place in this rectangle that is nearest to the given one.
    fn nearest(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (
            x.clamp(self.x, self.x + self.width - 1),
            y.clamp(self.y, self.y + self.height - 1),
        )
    }
}

/// `place` if it is on a screen, or else the nearest place that is: screens
/// of different sizes leave corners of the desktop that no screen shows.
pub fn on_a_screen(place: (i32, i32), screens: &[Rect]) -> (i32, i32) {
    let distance = |near: (i32, i32)| {
        let (dx, dy) = (
            i64::from(near.0) - i64::from(place.0),
            i64::from(near.1) - i64::from(place.1),
        );
        dx * dx + dy * dy
    };
    screens
        .iter()
        .filter(|screen| screen.width > 0 && screen.height > 0)
        .map(|screen| screen.nearest(place))
        .min_by_key(|near| distance(*near))
        .unwrap_or(place)
}

/// The pixel `at`, of the `size` that begin at `start`, as the number from 0
/// to 65535 that `SendInput` takes.
///
/// Microsoft documents both ends of that range but not the rounding between
/// them. This is the middle of the numbers that stand for the pixel, so that
/// it comes back right whichever way Windows rounds.
pub fn absolute(at: i32, start: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let offset = (i64::from(at) - i64::from(start)).clamp(0, size - 1);
    // Below 65536, because offset is at most size - 1.
    ((2 * offset + 1) * (FULL / 2) / size) as i32
}

/// Adds up fractions and hands out whole steps, so that slow movements
/// aren't lost and don't drift.
#[derive(Debug, Default)]
pub struct Whole {
    rest: f64,
}

impl Whole {
    /// The whole steps in what has been added so far. What isn't a number
    /// adds nothing, and one step is never more than `limit`.
    pub fn add(&mut self, amount: f64, limit: i32) -> i32 {
        if !amount.is_finite() {
            return 0;
        }
        let limit = f64::from(limit);
        let sum = (self.rest + amount).clamp(-limit, limit);
        self.rest = sum.fract();
        sum.trunc() as i32
    }
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
