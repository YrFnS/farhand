use super::*;

fn file(color: png::ColorType, depth: png::BitDepth, size: (u32, u32), bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size.0, size.1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    if color == png::ColorType::Indexed {
        encoder.set_palette(vec![9, 8, 7, 1, 2, 3]);
        encoder.set_trns(vec![255, 0]);
    }
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(bytes).unwrap();
    writer.finish().unwrap();
    out
}

#[test]
fn a_picture_comes_back_with_and_without_transparency() {
    for alpha in [255, 40] {
        let image = Image {
            width: 2,
            height: 2,
            rgba: [
                [1, 2, 3, alpha],
                [4, 5, 6, 255],
                [7, 8, 9, 255],
                [0, 0, 0, 255],
            ]
            .concat(),
        };
        assert_eq!(Image::from_png(&image.to_png().unwrap()), Some(image));
    }
}

#[test]
fn every_kind_of_png_is_read() {
    use png::BitDepth::{Eight, One, Sixteen};
    use png::ColorType::{Grayscale, GrayscaleAlpha, Indexed, Rgb};
    let rgba = |file: &[u8]| Image::from_png(file).unwrap().rgba;
    assert_eq!(rgba(&file(Grayscale, Eight, (1, 1), &[9])), [9, 9, 9, 255]);
    assert_eq!(
        rgba(&file(GrayscaleAlpha, Eight, (1, 1), &[9, 8])),
        [9, 9, 9, 8]
    );
    assert_eq!(
        rgba(&file(Rgb, Sixteen, (1, 1), &[1, 0, 2, 0, 3, 0])),
        [1, 2, 3, 255]
    );
    let indexed = file(Indexed, One, (2, 1), &[0b0100_0000]);
    assert_eq!(rgba(&indexed), [9, 8, 7, 255, 1, 2, 3, 0]);
}

#[test]
fn a_file_that_claims_to_be_huge_is_refused_before_it_is_read() {
    let mut png = file(
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        (1, 1),
        &[0],
    );
    // The width and height, whose check sum must match again.
    png[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let sum = crc(&png[12..29]);
    png[29..33].copy_from_slice(&sum.to_be_bytes());
    let decoder = png::Decoder::new(Cursor::new(&png));
    assert_eq!(decoder.read_info().unwrap().info().size(), (65536, 65536));
    assert_eq!(Image::from_png(&png), None);
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ if sum & 1 == 1 { 0xEDB8_8320 } else { 0 }
        })
    })
}

#[test]
fn damaged_files_are_refused() {
    let png = file(
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        (1, 1),
        &[1, 2, 3],
    );
    assert_eq!(Image::from_png(&png[..png.len() / 2]), None);
    assert_eq!(Image::from_png(b"not a picture"), None);
}
