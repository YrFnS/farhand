//! The bytes between the PC and the phone. Everything is big-endian.
//! `phone/.../Protocol.kt` is the other half.
//!
//! The phone opens with the six-digit code. The PC answers `OK00`, then the
//! screen's width and height. After that:
//! - PC to phone: kind (1), length (4), body
//! - phone to PC: kind (1), number (4)

use std::io::{self, Read, Write};

use crate::tap::Shown;

pub const WELCOME: &[u8; 4] = b"OK00";
pub const CODE_LEN: usize = 6;

pub const CONFIG: u8 = 1;
pub const FRAME: u8 = 2;
pub const PONG: u8 = 3;

pub const TAP: u8 = 1;
pub const PING: u8 = 2;

/// Bytes before the picture in a `FRAME` body: tap id, then the three times.
pub const FRAME_HEAD: usize = 16;

pub fn send(out: &mut impl Write, kind: u8, parts: [&[u8]; 2]) -> io::Result<()> {
    let length = (parts[0].len() + parts[1].len()) as u32;
    let mut message = Vec::with_capacity(5 + length as usize);
    message.push(kind);
    message.extend_from_slice(&length.to_be_bytes());
    message.extend_from_slice(parts[0]);
    message.extend_from_slice(parts[1]);
    out.write_all(&message)
}

/// The head of a frame. All zero when the frame is not the answer to a tap.
pub fn frame_head(shown: Option<Shown>) -> [u8; FRAME_HEAD] {
    let mut head = [0; FRAME_HEAD];
    if let Some(s) = shown {
        for (i, value) in [s.id, s.clicked, s.drawn, s.encoded]
            .into_iter()
            .enumerate()
        {
            head[i * 4..i * 4 + 4].copy_from_slice(&value.to_be_bytes());
        }
    }
    head
}

pub fn request(input: &mut impl Read) -> io::Result<(u8, u32)> {
    let mut bytes = [0; 5];
    input.read_exact(&mut bytes)?;
    Ok((
        bytes[0],
        u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_have_the_documented_bytes() {
        let mut out = Vec::new();
        let shown = Shown {
            id: 1,
            clicked: 2,
            drawn: 3,
            encoded: 0x0102_0304,
        };
        send(&mut out, FRAME, [&frame_head(Some(shown)), &[9, 9]]).unwrap();
        assert_eq!(
            out,
            [
                2, 0, 0, 0, 18, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 1, 2, 3, 4, 9, 9
            ]
        );
        assert_eq!(request(&mut &[TAP, 0, 0, 1, 0][..]).unwrap(), (TAP, 256));
    }
}
