use super::*;

const SIDE: usize = 24;
const HOT: (usize, usize) = (8, 6);

/// `#` is black, `o` white, `h` black that is half see through.
const WHITE_ARROW: [&str; 7] = [
    "##     ", //
    "#o#    ", "#oo#   ", "#ooo#  ", "#oooo# ", "#o#### ", "##     ",
];
const ARROW: [&str; 7] = [
    "oo     ", //
    "o#o    ", "o##o   ", "o###o  ", "o####o ", "o#oooo ", "oo     ",
];
const BEAM: [&str; 5] = ["###", " # ", " # ", " # ", "###"];

fn ground(colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let places = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    places
        .flat_map(|(x, y)| {
            let [r, g, b] = colour(x, y);
            [r, g, b, 0]
        })
        .collect()
}

fn plain(level: u8) -> Vec<u8> {
    ground(|_, _| [level; 3])
}

fn drawn(shape: &[&str], ground: &[u8], from: (usize, usize)) -> Vec<u8> {
    let mut with = ground.to_vec();
    for (y, row) in shape.iter().enumerate() {
        for (x, sign) in row.bytes().enumerate() {
            let at = ((from.1 + y) * SIDE + from.0 + x) * PIXEL;
            for part in &mut with[at..at + 3] {
                match sign {
                    b'#' => *part = 0,
                    b'o' => *part = 255,
                    b'h' => *part /= 2,
                    _ => {}
                }
            }
        }
    }
    with
}

fn seen(with: &[u8], without: &[u8], known: Option<&Lifted>) -> Seen {
    let pair = Pair {
        with,
        without,
        size: (SIDE, SIDE),
        hot: HOT,
    };
    look(&pair, known)
}

fn new(shape: &[&str], ground: &[u8]) -> Lifted {
    match seen(&drawn(shape, ground, HOT), ground, None) {
        Seen::New(lifted) => lifted,
        other @ (Seen::Nothing | Seen::Known | Seen::Unclear) => panic!("{other:?}"),
    }
}

/// What it makes on another ground.
fn put(lifted: &Lifted, ground: &[u8]) -> Vec<u8> {
    let mut out = ground.to_vec();
    for y in 0..lifted.size.1 {
        for x in 0..lifted.size.0 {
            let from = &lifted.rgba[(y * lifted.size.0 + x) * PIXEL..][..PIXEL];
            let at = ((HOT.1 + y - lifted.hot.1) * SIDE + HOT.0 + x - lifted.hot.0) * PIXEL;
            let solid = u32::from(from[3]);
            for part in 0..3 {
                let under = u32::from(out[at + part]) * (255 - solid);
                out[at + part] = ((u32::from(from[part]) * solid + under) / 255) as u8;
            }
        }
    }
    out
}

fn furthest(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

#[test]
fn a_pointer_lifted_from_one_ground_is_right_on_every_other() {
    let page = ground(|x, y| [60 + 7 * x as u8, 90, 200 - 6 * y as u8]);
    let grounds = [plain(255), plain(0), plain(128), page];
    for shape in [&ARROW, &WHITE_ARROW] {
        for from in &grounds {
            let lifted = new(shape, from);
            for to in &grounds {
                let (made, right) = (put(&lifted, to), drawn(shape, to, HOT));
                // A line that the ground hid is a guess at the corners.
                let far = made.iter().zip(&right).filter(|(a, b)| a.abs_diff(**b) > 3);
                let far = far.count().div_ceil(3);
                assert!(far <= 6, "{far} pixels of {shape:?}");
            }
        }
    }
}

#[test]
fn a_soft_shadow_stays_soft() {
    let shadow = ["hhhh", "hhhh", "hhhh"];
    let lifted = new(&shadow, &plain(255));
    let grey = plain(100);
    let off = furthest(&put(&lifted, &grey), &drawn(&shadow, &grey, HOT));
    assert!(off <= 1, "{off}");
}

#[test]
fn the_same_pointer_isnt_new_and_another_one_is() {
    let (light, grey) = (plain(230), plain(150));
    let arrow = new(&ARROW, &light);
    let still = seen(&drawn(&ARROW, &grey, HOT), &grey, Some(&arrow));
    assert_eq!(still, Seen::Known);
    let beam = seen(&drawn(&BEAM, &grey, (7, 4)), &grey, Some(&arrow));
    let Seen::New(beam) = beam else {
        panic!("{beam:?}");
    };
    // It points at its middle.
    assert_eq!(beam.hot, (2, 3));
}

#[test]
fn what_cant_be_the_pointer_isnt_taken_for_it() {
    let white = plain(255);
    assert_eq!(seen(&white, &white, None), Seen::Nothing);
    // The page changed between the two pictures.
    assert_eq!(seen(&plain(0), &white, None), Seen::Unclear);
    // At the edge of the screen only a part of it is there.
    let cut = drawn(&BEAM, &white, (0, 0));
    assert_eq!(seen(&cut, &white, None), Seen::Unclear);
    // Something else moved, far from where the pointer is.
    let other = drawn(&BEAM, &white, (18, 16));
    assert_eq!(seen(&other, &white, None), Seen::Unclear);
}

#[test]
fn a_known_pointer_is_known_at_the_edge_too() {
    let grey = plain(150);
    let arrow = new(&ARROW, &grey);
    // The screen ends right of it.
    let with = drawn(&ARROW, &grey, HOT);
    let cut = |bytes: &[u8]| -> Vec<u8> {
        bytes
            .as_chunks::<{ SIDE * PIXEL }>()
            .0
            .iter()
            .flat_map(|row| row[..12 * PIXEL].to_vec())
            .collect()
    };
    let (with, without) = (cut(&with), cut(&grey));
    let pair = Pair {
        with: &with,
        without: &without,
        size: (12, SIDE),
        hot: HOT,
    };
    assert_eq!(look(&pair, Some(&arrow)), Seen::Known);
    assert_eq!(look(&pair, None), Seen::Unclear);
}

#[test]
fn a_large_one_is_halved_for_the_wire() {
    let side = 128;
    let mut large = Lifted {
        size: (side, side),
        hot: (64, 20),
        rgba: [10, 20, 30, 255].repeat(side * side),
    };
    let picture = large.picture(200).unwrap();
    assert_eq!((picture.width, picture.height), (64, 64));
    assert_eq!((picture.hot, picture.scale), ((32, 10), 100));
    assert_eq!(picture.rgba[..4], [10, 20, 30, 255]);
    // No pointer is that large on a screen without scaling.
    assert_eq!(large.picture(100), None);
    large.size = (64, 256);
    assert_eq!(large.picture(200), None);
}
