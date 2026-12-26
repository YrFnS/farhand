//! With the pointer held to a window, X11 tells of each raw movement twice:
//! once for the window that holds it and once for the root. winit passes both
//! on without their times.

/// So many movements without a twin, and the server doesn't do it.
const ALONE: u32 = 3;

#[derive(Default)]
pub struct Twins {
    last: Option<(f64, f64)>,
    alone: u32,
}

impl Twins {
    /// Whether this movement is told of for the second time.
    pub fn again(&mut self, delta: (f64, f64)) -> bool {
        if self.alone >= ALONE {
            return false;
        }
        if self.last == Some(delta) {
            self.last = None;
            return true;
        }
        // The one before it had none.
        self.alone += u32::from(self.last.is_some());
        self.last = Some(delta);
        false
    }
}

#[cfg(test)]
#[path = "twins_tests.rs"]
mod tests;
