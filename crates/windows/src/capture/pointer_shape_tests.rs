use super::*;

const GREY: [u8; 3] = [10, 100, 200];

fn drawn(shape: &Shape) -> Vec<[u8; 3]> {
    let (over, _) = shape.over.as_chunks::<4>();
    let (flip, _) = shape.flip.as_chunks::<4>();
    over.iter()
        .zip(flip)
        .map(|(over, flip)| laid_over(GREY, *over, *flip))
        .collect()
}

/// Black, white, the screen itself, the screen inverted.
#[test]
fn a_monochrome_pointer_has_four_colours() {
    // Nine pixels wide, so the second byte of a row counts too.
    let mask = [0b0011_0000, 0b1000_0000];
    let flip = [0b0101_0000, 0b1000_0000];
    let shape = Shape::read(Kind::Monochrome, 9, 2, 2, &[mask, flip].concat()).unwrap();
    assert_eq!((shape.width, shape.height), (9, 1));
    let inverted = [245, 155, 55];
    let colours = drawn(&shape);
    assert_eq!(colours[..4], [[0; 3], [255; 3], GREY, inverted]);
    assert_eq!(colours[8], inverted);
}

#[test]
fn a_colour_pointer_covers_as_much_as_it_says() {
    let row = [1, 2, 3, 0, 1, 2, 3, 255, 110, 0, 0, 128];
    let shape = Shape::read(Kind::Colour, 3, 1, 12, &row).unwrap();
    assert_eq!(drawn(&shape), [GREY, [1, 2, 3], [60, 50, 100]]);
}

#[test]
fn a_masked_pointer_replaces_or_flips() {
    // Four bytes of padding end each row.
    let bytes = [7, 8, 9, 0, 99, 99, 99, 99, 255, 0, 1, 255, 99, 99, 99, 99];
    let shape = Shape::read(Kind::MaskedColour, 1, 2, 8, &bytes).unwrap();
    assert_eq!(drawn(&shape), [[7, 8, 9], [245, 100, 201]]);
}

#[test]
fn numbers_that_do_not_fit_are_refused() {
    assert_eq!(Shape::read(Kind::Colour, 2, 2, 8, &[0; 15]), None);
    assert_eq!(Shape::read(Kind::Colour, 2, 1, 4, &[0; 64]), None);
    assert_eq!(Shape::read(Kind::Monochrome, 8, 1, 1, &[0; 8]), None);
    assert_eq!(Shape::read(Kind::Colour, 0, 0, 0, &[]), None);
    let huge = u32::MAX;
    assert_eq!(Shape::read(Kind::MaskedColour, huge, huge, huge, &[]), None);
}
