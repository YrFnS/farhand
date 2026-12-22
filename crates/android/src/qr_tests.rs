use super::*;

const LINK: &str = "farhand://pair/a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5?at=192.0.2.1:47800";

/// `text` as a picture, `scale` pixels to a square.
fn picture(text: &str, scale: usize) -> (Vec<u8>, usize) {
    let code = draw(text).unwrap();
    let side = (code.len() + 8) * scale;
    let mut bytes = vec![220; side * side];
    for (y, row) in bytes.chunks_mut(side).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let square = |at: usize| (at / scale).checked_sub(4);
            let dark = square(y)
                .zip(square(x))
                .and_then(|(y, x)| code.get(y)?.get(x).copied());
            if dark == Some(true) {
                *pixel = 40;
            }
        }
    }
    (bytes, side)
}

#[test]
fn what_is_drawn_can_be_read() {
    for scale in [2, 3, 5, 13] {
        let (bytes, side) = picture(LINK, scale);
        let luma = Luma::new(&bytes, side, side, side).unwrap();
        assert_eq!(luma.read().as_deref(), Some(LINK), "at {scale}");
    }
}

#[test]
fn a_large_picture_is_made_smaller_only_while_that_works() {
    let (code, side) = picture(LINK, 3);
    let (width, height) = (ENOUGH * 2, side);
    let mut bytes = vec![220; width * height];
    for (row, from) in bytes.chunks_mut(width).zip(code.chunks(side)) {
        row[..side].copy_from_slice(from);
    }
    let luma = Luma::new(&bytes, width, height, width).unwrap();
    assert_eq!(luma.read_every(2), None);
    assert_eq!(luma.read().as_deref(), Some(LINK));
}

#[test]
fn a_plane_has_to_hold_its_picture() {
    let bytes = [0; 100];
    assert!(Luma::new(&bytes, 10, 10, 10).is_some());
    // The last row may stop early, the others not.
    assert!(Luma::new(&bytes, 4, 10, 10).is_some());
    assert!(Luma::new(&bytes[..94], 4, 10, 10).is_some());
    assert!(Luma::new(&bytes[..93], 4, 10, 10).is_none());
    assert!(Luma::new(&bytes, 10, 10, 9).is_none());
    assert!(Luma::new(&bytes, 10, 11, 10).is_none());
    assert!(Luma::new(&bytes, 0, 10, 10).is_none());
    assert!(Luma::new(&bytes, 10, 0, 10).is_none());
    assert!(Luma::new(&bytes, 1, usize::MAX, usize::MAX).is_none());
}

#[test]
fn too_much_text_has_no_code() {
    assert!(draw(&"x".repeat(5_000)).is_none());
}
