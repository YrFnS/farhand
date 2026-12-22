//! Just enough of H.264 and HEVC to tell what a picture is.

use farhand_proto::Codec;

/// The units of an Annex B stream, without their start codes.
pub(crate) fn units(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = after_start_code(bytes, 0);
    std::iter::from_fn(move || {
        let start = rest?;
        rest = after_start_code(bytes, start);
        // The start code itself, and the zeros that may go before it.
        let mut end = rest.map_or(bytes.len(), |next| next - 3);
        while end > start && bytes[end - 1] == 0 {
            end -= 1;
        }
        Some(&bytes[start..end])
    })
}

fn after_start_code(bytes: &[u8], from: usize) -> Option<usize> {
    bytes[from..]
        .windows(3)
        .position(|w| w == [0, 0, 1])
        .map(|at| from + at + 3)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    /// VPS, SPS or PPS, with a bit for each.
    Parameters(u8),
    /// Part of a picture that a decoder can start at.
    KeySlice,
    Slice,
    Other,
}

const ALL_H264: u8 = 0b011;
const ALL_HEVC: u8 = 0b111;

pub(crate) fn kind(codec: Codec, unit: &[u8]) -> Unit {
    let Some(&head) = unit.first() else {
        return Unit::Other;
    };
    match codec {
        Codec::H264 => match head & 0x1f {
            7 => Unit::Parameters(0b001),
            8 => Unit::Parameters(0b010),
            5 => Unit::KeySlice,
            1..=4 => Unit::Slice,
            _ => Unit::Other,
        },
        Codec::Hevc => match (head >> 1) & 0x3f {
            32 => Unit::Parameters(0b001),
            33 => Unit::Parameters(0b010),
            34 => Unit::Parameters(0b100),
            16..=21 => Unit::KeySlice,
            0..=9 => Unit::Slice,
            _ => Unit::Other,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Contents {
    /// A decoder can start at this picture.
    pub key: bool,
    /// All its parameter sets come before it.
    pub parameters: bool,
}

/// `None` when there is no picture in it, as when it isn't Annex B.
pub(crate) fn look(codec: Codec, bytes: &[u8]) -> Option<Contents> {
    if !bytes.starts_with(&[0, 0, 1]) && !bytes.starts_with(&[0, 0, 0, 1]) {
        return None;
    }
    let mut seen = 0;
    for unit in units(bytes) {
        let key = match kind(codec, unit) {
            Unit::Parameters(which) => {
                seen |= which;
                continue;
            }
            Unit::Other => continue,
            Unit::KeySlice => true,
            Unit::Slice => false,
        };
        let all = match codec {
            Codec::H264 => ALL_H264,
            Codec::Hevc => ALL_HEVC,
        };
        return Some(Contents {
            key,
            parameters: seen == all,
        });
    }
    None
}
