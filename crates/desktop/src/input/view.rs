//! Where the remote picture sits in the window, and which place in it is
//! under the pointer. All in the window's own pixels.

/// The whole picture is shown, with bars where the shapes differ. Zoomed in,
/// it slides with the pointer: at an edge of the window the pointer is at
/// that edge of the picture, so every place can be reached without dragging.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub window: (f32, f32),
    pub picture: (f32, f32),
    zoom: f32,
    /// How far the pointer is across the window, from 0 to 1.
    pointer: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

const MOST_ZOOM: f32 = 8.0;

impl View {
    pub fn new() -> Self {
        Self {
            window: (1.0, 1.0),
            picture: (16.0, 9.0),
            zoom: 1.0,
            pointer: (0.5, 0.5),
        }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The whole picture as it is drawn. Zoomed, it reaches out of the
    /// window.
    pub fn drawn(&self) -> Rect {
        let scale = (self.window.0 / self.picture.0).min(self.window.1 / self.picture.1);
        // Whole pixels, so that a picture of the window's own size stays
        // sharp.
        let size = |side: f32| (side * scale * self.zoom).round().max(1.0);
        let (w, h) = (size(self.picture.0), size(self.picture.1));
        let start = |window: f32, side: f32, pointer: f32| {
            if side <= window {
                ((window - side) / 2.0).floor()
            } else {
                (window - side) * pointer
            }
        };
        Rect {
            x: start(self.window.0, w, self.pointer.0),
            y: start(self.window.1, h, self.pointer.1),
            w,
            h,
        }
    }

    /// The place in the picture under a point of the window, from 0 to 1, and
    /// whether the point is on the picture at all. Beside it, the nearest
    /// edge counts.
    pub fn point(&mut self, x: f32, y: f32) -> ((f32, f32), bool) {
        self.pointer = (
            (x / self.window.0).clamp(0.0, 1.0),
            (y / self.window.1).clamp(0.0, 1.0),
        );
        let drawn = self.drawn();
        let place = ((x - drawn.x) / drawn.w, (y - drawn.y) / drawn.h);
        let inside = (0.0..=1.0).contains(&place.0) && (0.0..=1.0).contains(&place.1);
        ((place.0.clamp(0.0, 1.0), place.1.clamp(0.0, 1.0)), inside)
    }

    /// Whole steps of a wheel, or parts of one. Positive is closer.
    pub fn zoom_by(&mut self, steps: f32) {
        let zoom = (self.zoom * 1.2_f32.powf(steps)).clamp(1.0, MOST_ZOOM);
        self.zoom = if zoom < 1.01 { 1.0 } else { zoom };
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
