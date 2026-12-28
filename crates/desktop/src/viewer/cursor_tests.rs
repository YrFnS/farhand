use super::*;

/// Red on the left, half of a blue on the right.
fn picture(width: u8, height: u8, scale: u16) -> PointerPicture {
    let row = (0..width).flat_map(|x| {
        if x < width / 2 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 128]
        }
    });
    let row: Vec<u8> = row.collect();
    PointerPicture {
        width,
        height,
        hot: (width / 2, 1),
        scale,
        rgba: row.repeat(height.into()),
    }
}

fn pixel(sized: &Sized, x: usize, y: usize) -> [u8; 4] {
    let at = (y * sized.size.0 + x) * 4;
    sized.rgba[at..at + 4].try_into().expect("four bytes")
}

#[test]
fn on_a_screen_of_the_same_scale_it_is_the_same_picture() {
    let sized = resized(&picture(10, 20, 150), 1.5);
    assert_eq!((sized.size, sized.hot), ((12, 24), (5, 1)));
    assert_eq!(pixel(&sized, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&sized, 9, 19), [0, 0, 255, 128]);
    // Only room.
    assert_eq!(pixel(&sized, 10, 0)[3], 0);
    assert_eq!(pixel(&sized, 0, 20)[3], 0);
}

#[test]
fn it_is_as_large_as_other_things_on_this_screen() {
    let large = resized(&picture(10, 20, 100), 2.0);
    assert_eq!((large.size, large.hot), ((24, 48), (10, 2)));
    assert_eq!(pixel(&large, 9, 39), [255, 0, 0, 255]);
    assert_eq!(pixel(&large, 10, 0), [0, 0, 255, 128]);

    let small = resized(&picture(20, 40, 200), 1.0);
    assert_eq!((small.size, small.hot), ((12, 24), (5, 0)));
    assert_eq!(pixel(&small, 4, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&small, 5, 19), [0, 0, 255, 128]);
}

#[test]
fn an_edge_is_as_solid_as_what_it_covers() {
    // Three pixels become two, so the first one has half of a blue one too.
    let sized = resized(&picture(3, 2, 150), 1.0);
    assert_eq!(pixel(&sized, 0, 0), [204, 0, 51, 213]);
    assert_eq!(pixel(&sized, 1, 0), [0, 0, 255, 128]);
}

#[test]
fn no_picture_is_too_large_or_too_small_for_a_system() {
    for (side, from, to) in [(96, 25, 10.0), (96, 1000, 1.0), (1, 1000, 1.0)] {
        let sized = resized(&picture(side, side, from), to);
        assert!((12..=264).contains(&sized.size.0), "{:?}", sized.size);
        assert!(sized.hot.0 < sized.size.0 && sized.hot.1 < sized.size.1);
        assert!(drawn(&picture(side, side, from), to).is_ok());
    }
}
