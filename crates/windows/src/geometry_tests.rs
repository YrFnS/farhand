use super::*;

const LEFT: Rect = Rect {
    x: -1920,
    y: 200,
    width: 1920,
    height: 1080,
};
const MAIN: Rect = Rect {
    x: 0,
    y: 0,
    width: 3840,
    height: 2160,
};

#[test]
fn both_edges_of_a_screen_belong_to_it() {
    assert_eq!(LEFT.pixel(0.0, 0.0), Some((-1920, 200)));
    assert_eq!(LEFT.pixel(1.0, 1.0), Some((-1, 1279)));
    assert_eq!(LEFT.pixel(0.5, 0.5), Some((-960, 740)));
    assert_eq!(LEFT.pixel(-3.0, 7.0), Some((-1920, 1279)));
}

#[test]
fn nonsense_is_no_place() {
    assert_eq!(MAIN.pixel(f32::NAN, 0.0), None);
    assert_eq!(MAIN.pixel(0.0, f32::INFINITY), None);
}

/// A viewer may name a pixel by its edge or by its middle.
#[test]
fn every_pixel_survives_being_a_fraction() {
    for size in [1, 2, 768, 1080, 1366, 1440, 1920, 2160, 2560, 3840, 7680] {
        let screen = Rect {
            x: 0,
            y: 0,
            width: size,
            height: 1,
        };
        for pixel in 0..size {
            let edge = pixel as f32 / size as f32;
            let middle = (pixel as f32 + 0.5) / size as f32;
            assert_eq!(screen.pixel(edge, 0.0), Some((pixel, 0)), "{size}");
            assert_eq!(screen.pixel(middle, 0.0), Some((pixel, 0)), "{size}");
        }
    }
}

/// The ways Windows and others are known or likely to turn the number back.
#[test]
fn every_pixel_survives_the_absolute_number_however_it_is_rounded() {
    for (start, size) in [(0, 1), (0, 1080), (-1920, 5760), (-7, 1367), (100, 15360)] {
        for at in start..start + size {
            let number = i64::from(absolute(at, start, size));
            assert!((0..65_536).contains(&number));
            let (size, offset) = (i64::from(size), i64::from(at - start));
            assert_eq!(number * size / 65_536, offset);
            assert_eq!(number * size / 65_535, offset);
            assert_eq!((number * (size - 1) + 32_767) / 65_535, offset);
        }
    }
}

#[test]
fn a_place_off_the_desktop_becomes_the_nearest_on_it() {
    let screens = [MAIN, LEFT];
    assert_eq!(on_a_screen((10, 10), &screens), (10, 10));
    assert_eq!(on_a_screen((-10, 250), &screens), (-10, 250));
    // Above the smaller screen, beside the larger one.
    assert_eq!(on_a_screen((-500, 190), &screens), (-500, 200));
    assert_eq!(on_a_screen((-3, 100), &screens), (0, 100));
    assert_eq!(on_a_screen((9000, 9000), &screens), (3839, 2159));
    assert_eq!(on_a_screen((1, 2), &[]), (1, 2));
}

#[test]
fn slow_movements_add_up() {
    let mut whole = Whole::default();
    let steps: Vec<i32> = (0..8).map(|_| whole.add(0.25, 100)).collect();
    assert_eq!(steps, [0, 0, 0, 1, 0, 0, 0, 1]);
    assert_eq!(whole.add(-1.5, 100), -1);
    assert_eq!(whole.add(-0.5, 100), -1);
    assert_eq!(whole.add(f64::NAN, 100), 0);
    assert_eq!(whole.add(1e30, 100), 100);
}
