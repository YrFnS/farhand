use farhand_proto::{FrameError, decode, write_frame};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{Error, Result};

/// Memory grows with what arrives past this, not with what was promised.
const FIRST_BYTES: usize = 64 * 1024;

/// The async side of `farhand_proto::write_frame`: the same bytes.
pub(crate) async fn write_message<T, W>(to: &mut W, message: &T, limit: usize) -> Result<()>
where
    T: Serialize,
    W: AsyncWrite + Unpin + Send,
{
    let mut bytes = Vec::new();
    write_frame(&mut bytes, message, limit).map_err(broken)?;
    to.write_all(&bytes).await.map_err(broken)?;
    to.flush().await.map_err(broken)
}

/// The async side of `farhand_proto::read_frame`.
pub(crate) async fn read_message<T, R>(from: &mut R, limit: usize) -> Result<T>
where
    T: DeserializeOwned,
    R: AsyncRead + Unpin + Send,
{
    let mut len = [0; 4];
    from.read_exact(&mut len).await.map_err(broken)?;
    let len = usize::try_from(u32::from_le_bytes(len)).unwrap_or(usize::MAX);
    if len > limit {
        return Err(broken(FrameError::TooLarge(len)));
    }
    let mut bytes = Vec::with_capacity(len.min(FIRST_BYTES));
    while bytes.len() < len {
        let left = (len - bytes.len()) as u64;
        let read = (&mut *from).take(left).read_buf(&mut bytes).await;
        if read.map_err(broken)? == 0 {
            return Err(broken(std::io::Error::from(
                std::io::ErrorKind::UnexpectedEof,
            )));
        }
    }
    decode(&bytes).map_err(broken)
}

pub(super) fn broken(error: impl Into<FrameError>) -> Error {
    match error.into() {
        FrameError::Io(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            Error::Network(String::from("the connection broke off"))
        }
        error @ (FrameError::Io(_) | FrameError::TooLarge(_) | FrameError::Malformed(_)) => {
            Error::Network(error.to_string())
        }
    }
}
