use super::*;

/// A DIB behind the first kind of header.
fn dib(size: (i32, i32), bits: u16, compression: u32, colours: u32, rest: &[u8]) -> Vec<u8> {
    let mut dib = Vec::new();
    dib.extend(40_u32.to_le_bytes());
    dib.extend(size.0.to_le_bytes());
    dib.extend(size.1.to_le_bytes());
    dib.extend(1_u16.to_le_bytes());
    dib.extend(bits.to_le_bytes());
    dib.extend(compression.to_le_bytes());
    dib.extend([0; 12]);
    dib.extend(colours.to_le_bytes());
    dib.extend([0; 4]);
    dib.extend(rest);
    dib
}

fn pixels(dib: &[u8]) -> Vec<[u8; 4]> {
    read(dib).unwrap().rgba.as_chunks::<4>().0.to_vec()
}

#[test]
fn what_is_written_comes_back() {
    let image = Image {
        width: 3,
        height: 2,
        rgba: (0..24).map(|i| i * 10).collect(),
    };
    let dib = write(&image);
    assert_eq!(dib.len(), V5_HEADER + 24);
    assert_eq!(read(&dib), Some(image));
}

#[test]
fn rows_go_up_and_are_filled_to_four_bytes() {
    let rest = [1, 2, 3, 0, 4, 5, 6, 0];
    assert_eq!(
        pixels(&dib((1, 2), 24, BI_RGB, 0, &rest)),
        [[6, 5, 4, 255], [3, 2, 1, 255]]
    );
    assert_eq!(
        pixels(&dib((1, -2), 24, BI_RGB, 0, &rest)),
        [[3, 2, 1, 255], [6, 5, 4, 255]]
    );
}

#[test]
fn the_unused_byte_of_a_plain_picture_is_not_transparency() {
    assert_eq!(
        pixels(&dib((1, 1), 32, BI_RGB, 0, &[1, 2, 3, 0])),
        [[3, 2, 1, 255]]
    );
}

#[test]
fn sixteen_bits_are_stretched_to_the_full_range() {
    let rest = [0xFF, 0x7F, 0x00, 0x7C];
    assert_eq!(
        pixels(&dib((2, 1), 16, BI_RGB, 0, &rest)),
        [[255; 4], [255, 0, 0, 255]]
    );
}

#[test]
fn masks_come_after_the_header() {
    let masks: Vec<u8> = [0xF800_u32, 0x07E0, 0x001F]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let rest = [masks.as_slice(), &[0xE0, 0x07, 0x1F, 0x00]].concat();
    assert_eq!(
        pixels(&dib((2, 1), 16, BI_BITFIELDS, 0, &rest)),
        [[0, 255, 0, 255], [0, 0, 255, 255]]
    );
}

#[test]
fn small_numbers_are_looked_up_in_the_palette() {
    let palette = [[1, 2, 3, 0], [4, 5, 6, 0]].concat();
    let one = dib(
        (3, 1),
        1,
        BI_RGB,
        0,
        &[&palette[..], &[0b0100_0000, 0, 0, 0]].concat(),
    );
    let (a, b) = ([3, 2, 1, 255], [6, 5, 4, 255]);
    assert_eq!(pixels(&one), [a, b, a]);
    let four = dib(
        (2, 1),
        4,
        BI_RGB,
        2,
        &[&palette[..], &[0x01, 0, 0, 0]].concat(),
    );
    assert_eq!(pixels(&four), [a, b]);
    // A number past the end of the palette takes its last colour.
    let eight = dib(
        (2, 1),
        8,
        BI_RGB,
        2,
        &[&palette[..], &[0, 200, 0, 0]].concat(),
    );
    assert_eq!(pixels(&eight), [a, b]);
}

#[test]
fn transparency_that_is_zero_everywhere_is_a_mistake() {
    let image = Image {
        width: 1,
        height: 1,
        rgba: vec![9, 8, 7, 0],
    };
    assert_eq!(read(&write(&image)).unwrap().rgba, [9, 8, 7, 255]);
}

#[test]
fn nonsense_is_refused_without_a_panic() {
    assert_eq!(read(&[]), None);
    assert_eq!(read(&dib((1, 1), 24, BI_RGB, 0, &[1, 2, 3])), None);
    assert_eq!(read(&dib((0, 1), 24, BI_RGB, 0, &[0; 4])), None);
    assert_eq!(read(&dib((-5, 1), 24, BI_RGB, 0, &[0; 64])), None);
    assert_eq!(
        read(&dib((i32::MAX, i32::MIN), 32, BI_RGB, 0, &[0; 64])),
        None
    );
    assert_eq!(read(&dib((1, 1), 32, BI_RGB, u32::MAX, &[0; 64])), None);
    assert_eq!(read(&dib((4, 4), 8, 1, 0, &[0; 2048])), None);
    let good = write(&Image {
        width: 2,
        height: 2,
        rgba: vec![5; 16],
    });
    for end in 0..good.len() {
        assert_eq!(read(&good[..end]), None, "{end}");
    }
}
