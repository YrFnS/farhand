//! Cuts ffmpeg's FLV output into H.264 frames. FLV is used because each
//! frame says its own length, so a frame is known to be whole at once and
//! not only when the next one starts.

use std::io::{self, Read};

use crate::Result;

const START: [u8; 4] = [0, 0, 0, 1];
const VIDEO: u8 = 9;
const LARGEST: usize = 16 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Unit {
    /// SPS and PPS, with start codes.
    Config(Vec<u8>),
    /// One frame, with start codes.
    Frame { key: bool, data: Vec<u8> },
}

pub struct Reader<R> {
    input: R,
}

impl<R: Read> Reader<R> {
    pub fn open(mut input: R) -> Result<Self> {
        let mut header = [0; 13];
        input.read_exact(&mut header).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => "ffmpeg ended before the first frame".into(),
            _ => e.to_string(),
        })?;
        if &header[..3] != b"FLV" {
            return Err("ffmpeg did not answer with FLV".into());
        }
        Ok(Self { input })
    }

    /// The next frame, or None once ffmpeg has ended.
    pub fn next(&mut self) -> Result<Option<Unit>> {
        loop {
            let mut head = [0; 11];
            match self.input.read_exact(&mut head) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                other => other?,
            }
            let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
            // The body, then the four bytes that repeat its length.
            let mut body = vec![0; size + 4];
            self.input.read_exact(&mut body)?;
            body.truncate(size);
            if head[0] == VIDEO
                && let Some(unit) = video(&body)?
            {
                return Ok(Some(unit));
            }
        }
    }
}

fn video(body: &[u8]) -> Result<Option<Unit>> {
    let [first, kind, _, _, _, data @ ..] = body else {
        return Ok(None);
    };
    if first & 0x0f != 7 {
        return Err("the video is not H.264".into());
    }
    match kind {
        0 => Ok(Some(Unit::Config(
            parameter_sets(data).ok_or("broken H.264 header")?,
        ))),
        1 => {
            let data = annex_b(data).ok_or("broken H.264 frame")?;
            Ok(Some(Unit::Frame {
                key: first >> 4 == 1,
                data,
            }))
        }
        _ => Ok(None),
    }
}

fn parameter_sets(avcc: &[u8]) -> Option<Vec<u8>> {
    // Lengths of four bytes are what ffmpeg writes and what annex_b reads.
    if avcc.get(4)? & 3 != 3 {
        return None;
    }
    let mut out = Vec::new();
    let mut rest = avcc.get(5..)?;
    for mask in [0x1f, 0xff] {
        let count = rest.first()? & mask;
        rest = &rest[1..];
        for _ in 0..count {
            let size = usize::from(u16::from_be_bytes(*rest.first_chunk()?));
            out.extend_from_slice(&START);
            out.extend_from_slice(rest.get(2..2 + size)?);
            rest = &rest[2 + size..];
        }
    }
    Some(out)
}

fn annex_b(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    while !data.is_empty() {
        let size = u32::from_be_bytes(*data.first_chunk()?) as usize;
        if size > LARGEST {
            return None;
        }
        out.extend_from_slice(&START);
        out.extend_from_slice(data.get(4..4 + size)?);
        data = &data[4 + size..];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(kind: u8, body: &[u8]) -> Vec<u8> {
        let size = (body.len() as u32).to_be_bytes();
        let mut out = vec![kind, size[1], size[2], size[3], 0, 0, 0, 0, 0, 0, 0];
        out.extend_from_slice(body);
        out.extend_from_slice(&(body.len() as u32 + 11).to_be_bytes());
        out
    }

    fn stream(tags: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"FLV\x01\x01\0\0\0\x09\0\0\0\0".to_vec();
        out.extend(tags.concat());
        out
    }

    #[test]
    fn frames_come_out_with_start_codes() {
        let bytes = stream(&[
            tag(18, b"metadata"),
            tag(
                VIDEO,
                &[
                    0x17, 0, 0, 0, 0, 1, 66, 0, 30, 0xff, 0xe1, 0, 2, 0x67, 9, 1, 0, 1, 0x68,
                ],
            ),
            tag(
                VIDEO,
                &[0x17, 1, 0, 0, 0, 0, 0, 0, 2, 0x65, 5, 0, 0, 0, 1, 6],
            ),
            tag(VIDEO, &[0x27, 1, 0, 0, 0, 0, 0, 0, 1, 0x41]),
        ]);
        let mut reader = Reader::open(&bytes[..]).unwrap();
        assert_eq!(
            reader.next().unwrap(),
            Some(Unit::Config(vec![0, 0, 0, 1, 0x67, 9, 0, 0, 0, 1, 0x68]))
        );
        assert_eq!(
            reader.next().unwrap(),
            Some(Unit::Frame {
                key: true,
                data: vec![0, 0, 0, 1, 0x65, 5, 0, 0, 0, 1, 6]
            })
        );
        assert_eq!(
            reader.next().unwrap(),
            Some(Unit::Frame {
                key: false,
                data: vec![0, 0, 0, 1, 0x41]
            })
        );
        assert_eq!(reader.next().unwrap(), None);
    }

    #[test]
    fn a_length_past_the_end_is_an_error() {
        let bytes = stream(&[tag(VIDEO, &[0x27, 1, 0, 0, 0, 0, 0, 9, 9, 0x41])]);
        assert!(Reader::open(&bytes[..]).unwrap().next().is_err());
    }
}
