use super::*;

/// `text` holds rows of one letter a pixel, as Windows hands them out.
fn seen(turn: Turn, text: &str) -> Vec<String> {
    let rows: Vec<Vec<char>> = text.split('/').map(|row| row.chars().collect()).collect();
    let size = turn.seen((rows[0].len() as u32, rows.len() as u32));
    let [column, row] = turn.rows(size);
    let at = |r: Row, x: u32, y: u32| (r[0] * x as i32 + r[1] * y as i32 + r[2]) as usize;
    (0..size.1)
        .map(|y| {
            (0..size.0)
                .map(|x| rows[at(row, x, y)][at(column, x, y)])
                .collect()
        })
        .collect()
}

#[test]
fn a_picture_turns_clockwise() {
    assert_eq!(seen(Turn::None, "abc/def"), ["abc", "def"]);
    assert_eq!(seen(Turn::Quarter, "abc/def"), ["da", "eb", "fc"]);
    assert_eq!(seen(Turn::Half, "abc/def"), ["fed", "cba"]);
    assert_eq!(seen(Turn::ThreeQuarters, "abc/def"), ["cf", "be", "ad"]);
}
