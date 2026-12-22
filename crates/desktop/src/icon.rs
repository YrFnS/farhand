//! The app's picture, for windows that Slint doesn't make.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Pixels, width and height.
pub fn app() -> (Vec<u8>, u32, u32) {
    let png = include_bytes!("../assets/tray.png");
    let pixels: Option<SharedPixelBuffer<Rgba8Pixel>> = Image::load_from_data(png, Some("png"))
        .ok()
        .and_then(|image| image.to_rgba8());
    pixels.map_or_else(
        || (vec![0; 4], 1, 1),
        |pixels| (pixels.as_bytes().to_vec(), pixels.width(), pixels.height()),
    )
}
