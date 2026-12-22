//! Notices a picture that never came. FFmpeg's H.264 decoder silently paints
//! over the gap, and every later picture would carry the damage. Its HEVC
//! decoder marks such pictures itself, from FFmpeg 7.1 on.

use farhand_proto::Codec;

use crate::annexb::{Unit, kind, units};

/// How H.264 numbers its pictures, from the parameter set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Numbering {
    bits: u32,
    gaps_allowed: bool,
}

pub(crate) struct Order {
    codec: Codec,
    numbering: Option<Numbering>,
    /// The number of the last picture that others refer to.
    last: u32,
}

impl Order {
    pub fn new(codec: Codec) -> Self {
        Self {
            codec,
            numbering: None,
            last: 0,
        }
    }

    /// Whether the picture comes after the one before. True when it can't be
    /// told: only what is surely wrong counts.
    pub fn follows(&mut self, picture: &[u8]) -> bool {
        match self.codec {
            Codec::H264 => self.h264(picture).unwrap_or(true),
            Codec::Hevc => true,
        }
    }

    fn h264(&mut self, picture: &[u8]) -> Option<bool> {
        for unit in units(picture) {
            match kind(Codec::H264, unit) {
                Unit::Parameters(_) if unit[0] & 0x1f == 7 => self.numbering = numbering(unit),
                Unit::Parameters(_) | Unit::Other => {}
                Unit::KeySlice => {
                    self.last = 0;
                    return Some(true);
                }
                Unit::Slice => {
                    let numbering = self.numbering?;
                    // The number is near the start of the slice.
                    let head = unescape(&unit[1..unit.len().min(32)]);
                    let mut bits = Bits::new(&head);
                    bits.number()?; // first_mb_in_slice
                    bits.number()?; // slice_type
                    bits.number()?; // pic_parameter_set_id
                    let number = bits.take(numbering.bits)?;
                    let next = (self.last + 1) & ((1 << numbering.bits) - 1);
                    let follows = numbering.gaps_allowed || [self.last, next].contains(&number);
                    if unit[0] & 0x60 != 0 {
                        self.last = number;
                    }
                    return Some(follows);
                }
            }
        }
        None
    }
}

/// Reads a sequence parameter set as far as it is of use here (H.264,
/// section 7.3.2.1.1).
fn numbering(unit: &[u8]) -> Option<Numbering> {
    let data = unescape(&unit[1..]);
    let mut bits = Bits::new(&data);
    let profile = bits.take(8)?;
    bits.take(16)?; // constraint flags, level
    bits.number()?; // seq_parameter_set_id
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
        let chroma = bits.number()?;
        if chroma == 3 {
            bits.take(1)?; // separate_colour_plane_flag
        }
        bits.number()?; // bit_depth_luma_minus8
        bits.number()?; // bit_depth_chroma_minus8
        bits.take(1)?; // qpprime_y_zero_transform_bypass_flag
        if bits.take(1)? == 1 {
            for list in 0..if chroma == 3 { 12 } else { 8 } {
                if bits.take(1)? == 1 {
                    skip_scaling_list(&mut bits, if list < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    let number_bits = bits.number()?.checked_add(4).filter(|&n| n <= 16)?;
    match bits.number()? {
        0 => {
            bits.number()?; // log2_max_pic_order_cnt_lsb_minus4
        }
        1 => {
            bits.take(1)?; // delta_pic_order_always_zero_flag
            bits.number()?; // offset_for_non_ref_pic, signed but as long
            bits.number()?; // offset_for_top_to_bottom_field
            for _ in 0..bits.number()?.min(255) {
                bits.number()?;
            }
        }
        _ => {}
    }
    bits.number()?; // max_num_ref_frames
    Some(Numbering {
        bits: number_bits,
        gaps_allowed: bits.take(1)? == 1,
    })
}

fn skip_scaling_list(bits: &mut Bits, size: usize) -> Option<()> {
    let (mut last, mut next) = (8i64, 8i64);
    for _ in 0..size {
        if next != 0 {
            let code = i64::from(bits.number()?);
            // Signed numbers go 0, 1, -1, 2, -2.
            let delta = if code % 2 == 1 {
                (code + 1) / 2
            } else {
                -code / 2
            };
            next = (last + delta).rem_euclid(256);
        }
        last = if next == 0 { last } else { next };
    }
    Some(())
}

/// Takes out the 3 that keeps two zeros from looking like a start code.
fn unescape(bytes: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut zeros = 0;
    for &byte in bytes {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.bytes.get(self.at / 8)?;
            value = value << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    /// An Exp-Golomb code.
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.take(1)? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros) - 1 + self.take(zeros)?)
    }
}
