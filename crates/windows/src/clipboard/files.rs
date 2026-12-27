//! Copied files as Windows has them on the clipboard: a `DROPFILES` record
//! and the paths after it, each with a zero at its end and one more after the
//! last.

/// Where the paths begin, a point, and two switches: 20 bytes.
const HEADER: usize = 20;
const WIDE: usize = 16;

/// The paths in Windows' own letters. `None` for the old form with one byte
/// a letter, which nothing has written for decades.
pub fn unpack(bytes: &[u8]) -> Option<Vec<Vec<u16>>> {
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    if number(WIDE)? == 0 {
        return None;
    }
    let start = usize::try_from(number(0)?).ok()?;
    let letters = bytes.get(start..)?.as_chunks().0;
    let letters = letters.iter().map(|pair| u16::from_le_bytes(*pair));
    let letters: Vec<u16> = letters.collect();
    let paths = letters.split(|letter| *letter == 0);
    let paths: Vec<Vec<u16>> = paths
        .take_while(|path| !path.is_empty())
        .map(<[u16]>::to_vec)
        .collect();
    (!paths.is_empty()).then_some(paths)
}

pub fn pack(paths: impl IntoIterator<Item = Vec<u16>>) -> Vec<u8> {
    let mut bytes = vec![0; HEADER];
    bytes[0] = HEADER as u8;
    bytes[WIDE] = 1;
    for path in paths {
        let letters = path.into_iter().filter(|letter| *letter != 0);
        bytes.extend(letters.chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    bytes
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
