use super::*;

fn shape(format: Format) -> Shape {
    // Two pixels of nothing at the end of each row.
    Shape {
        format,
        width: 3,
        height: 2,
        stride: 5 * 4,
    }
}

/// Pixels that say where they are: tens for the row, ones for the column.
fn picture() -> Vec<u8> {
    (0..2_u32)
        .flat_map(|y| (0..5).map(move |x| if x < 3 { y * 10 + x } else { 99 }))
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn turned(transform: Transform, upside_down: bool) -> ((u32, u32), Vec<u32>) {
    let mut out = Vec::new();
    let shape = shape(Format::Xrgb8888);
    let (size, format) = finish(&picture(), &shape, transform, upside_down, &mut out).unwrap();
    assert_eq!(format, PixelFormat::Bgrx);
    let pixels = out.as_chunks::<4>().0.iter();
    (size, pixels.map(|p| u32::from(p[0])).collect())
}

#[test]
fn rows_lose_their_gaps_and_come_the_right_way_up() {
    assert_eq!(
        turned(Transform::Normal, false),
        ((3, 2), vec![0, 1, 2, 10, 11, 12])
    );
    assert_eq!(
        turned(Transform::Normal, true),
        ((3, 2), vec![10, 11, 12, 0, 1, 2])
    );
    assert_eq!(
        turned(Transform::_180, false),
        ((3, 2), vec![12, 11, 10, 2, 1, 0])
    );
    // Upside down and turned by half is mirrored.
    assert_eq!(
        turned(Transform::_180, true),
        turned(Transform::Flipped, false)
    );
}

#[test]
fn a_quarter_turn_swaps_the_sides() {
    let (size, one) = turned(Transform::_90, false);
    assert_eq!((size, one), ((2, 3), vec![10, 0, 11, 1, 12, 2]));
    let (_, other) = turned(Transform::_270, false);
    assert_eq!(other, [2, 12, 1, 11, 0, 10]);
}

/// A mirrored screen is mirrored first and turned then.
#[test]
fn a_mirrored_picture_reads_the_right_way() {
    let flipped = |transform| turned(transform, false).1;
    assert_eq!(flipped(Transform::Flipped), [2, 1, 0, 12, 11, 10]);
    assert_eq!(flipped(Transform::Flipped90), [0, 10, 1, 11, 2, 12]);
    assert_eq!(flipped(Transform::Flipped180), [10, 11, 12, 0, 1, 2]);
    assert_eq!(flipped(Transform::Flipped270), [12, 2, 11, 1, 10, 0]);
}

#[test]
fn ten_bit_colours_lose_their_last_two_bits() {
    let (red, green, blue) = (0x3FF_u32, 0x200, 0x004);
    let one = Shape {
        format: Format::Xrgb2101010,
        width: 1,
        height: 1,
        stride: 4,
    };
    let mut out = Vec::new();
    let pixel = (red << 20 | green << 10 | blue).to_le_bytes();
    finish(&pixel, &one, Transform::Normal, false, &mut out).unwrap();
    assert_eq!(out, [0x01, 0x80, 0xFF, 0xFF]);
    let other = Shape {
        format: Format::Abgr2101010,
        ..one
    };
    let pixel = (blue << 20 | green << 10 | red).to_le_bytes();
    let (_, format) = finish(&pixel, &other, Transform::Normal, false, &mut out).unwrap();
    assert_eq!(
        (out, format),
        (vec![0x01, 0x80, 0xFF, 0xFF], PixelFormat::Bgrx)
    );
}

#[test]
fn a_shape_that_lies_is_refused() {
    let mut out = Vec::new();
    let good = shape(Format::Xrgb8888);
    let short = &picture()[1..];
    assert!(finish(short, &good, Transform::Normal, false, &mut out).is_none());
    for bad in [
        Shape { stride: 8, ..good },
        Shape { width: 0, ..good },
        Shape { height: 0, ..good },
        Shape {
            height: u32::MAX,
            ..good
        },
    ] {
        assert!(!bad.is_sound());
        assert!(finish(&picture(), &bad, Transform::Normal, false, &mut out).is_none());
    }
    assert!(colours(Format::C8).is_none());
}
