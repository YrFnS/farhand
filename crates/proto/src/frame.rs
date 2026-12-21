use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// The largest message a device accepts. Pictures' bytes and files are not
/// messages: they follow one, and have limits of their own.
pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("the message is {0} bytes, over the limit")]
    TooLarge(usize),
    #[error("the message makes no sense: {0}")]
    Malformed(#[from] postcard::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// A message as bytes, without its length.
pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, FrameError> {
    Ok(postcard::to_stdvec(message)?)
}

/// The whole of `bytes` as one message. Anything left over is an error.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, FrameError> {
    let (message, rest) = postcard::take_from_bytes(bytes)?;
    if rest.is_empty() {
        Ok(message)
    } else {
        Err(postcard::Error::DeserializeBadEncoding.into())
    }
}

/// Writes a message behind its length, four bytes with the lowest first.
/// `limit` is the reader's, so a message it would refuse never leaves.
pub fn write_frame<T: Serialize>(
    to: &mut impl Write,
    message: &T,
    limit: usize,
) -> Result<(), FrameError> {
    let bytes = encode(message)?;
    let len = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= limit)
        .ok_or(FrameError::TooLarge(bytes.len()))?;
    to.write_all(&len.to_le_bytes())?;
    to.write_all(&bytes)?;
    Ok(())
}

/// Reads what [`write_frame`] wrote. The limit is checked before any memory
/// is set aside.
pub fn read_frame<T: DeserializeOwned>(
    from: &mut impl Read,
    limit: usize,
) -> Result<T, FrameError> {
    let mut len = [0; 4];
    from.read_exact(&mut len)?;
    let len = usize::try_from(u32::from_le_bytes(len)).unwrap_or(usize::MAX);
    if len > limit {
        return Err(FrameError::TooLarge(len));
    }
    let mut bytes = vec![0; len];
    from.read_exact(&mut bytes)?;
    decode(&bytes)
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
