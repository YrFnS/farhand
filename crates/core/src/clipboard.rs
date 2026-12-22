//! A stand-in with the real part's interface, to be replaced by it. It carries
//! copies and knows echoes, and checks no more than the size.

use std::sync::Mutex;

use farhand_proto::{ClipboardContent, FrameError, decode, encode};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::util::lock;
use crate::{Error, Result};

/// Knows what this device put on its own clipboard for another one.
pub(crate) struct ClipboardGuard(Mutex<Option<ClipboardContent>>);

impl ClipboardGuard {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// `None` for an echo, for nothing and for too much.
    pub(crate) fn outgoing(
        &self,
        content: ClipboardContent,
        max_bytes: usize,
    ) -> Option<ClipboardContent> {
        let mut last = lock(&self.0);
        if content.is_empty() || last.as_ref() == Some(&content) {
            return None;
        }
        *last = None;
        (content.size() <= max_bytes).then_some(content)
    }

    /// Call it before putting `content` on this device's clipboard.
    pub(crate) fn incoming(&self, content: &ClipboardContent) {
        *lock(&self.0) = Some(content.clone());
    }
}

pub(crate) async fn send_content<W>(
    to: &mut W,
    content: &ClipboardContent,
    max_bytes: usize,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    if content.size() > max_bytes {
        return Err(failed("the copy is too large"));
    }
    let bytes = encode(content).map_err(failed)?;
    to.write_u64_le(bytes.len() as u64).await.map_err(failed)?;
    to.write_all(&bytes).await.map_err(failed)
}

pub(crate) async fn receive_content<R>(from: &mut R, max_bytes: usize) -> Result<ClipboardContent>
where
    R: AsyncRead + Unpin,
{
    let len = usize::try_from(from.read_u64_le().await.map_err(failed)?).unwrap_or(usize::MAX);
    if len > max_bytes.saturating_add(64) {
        return Err(failed(FrameError::TooLarge(len)));
    }
    let mut bytes = vec![0; len];
    from.read_exact(&mut bytes).await.map_err(failed)?;
    decode(&bytes).map_err(failed)
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Network(error.to_string())
}
