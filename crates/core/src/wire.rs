//! Messages and streams on a connection.
//!
//! Each message is what `farhand_proto::write_frame` writes: four bytes of
//! length, then the message. The first stream the viewer opens is the control
//! stream; every other one starts with a [`StreamKind`].
//!
//! A connection is closed with a [`Close`] code, so the other side learns the
//! reason even when the control stream can't deliver it any more.

use farhand_proto::{EndReason, FrameError, MAX_MESSAGE, StreamKind, decode};
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, VarInt};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Why a connection was closed. The numbers are part of the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Close {
    End(EndReason),
    /// Nobody has pairing open.
    NotPairing,
    /// The code or the link's secret didn't match.
    WrongCode,
    /// Someone else is being served; trying again soon may work.
    Busy,
    /// Pairing is done.
    Paired,
    /// A knock, and where it came from is the text beside this.
    Heard,
}

impl Close {
    pub(crate) fn code(self) -> u32 {
        match self {
            Self::End(EndReason::Closed) => 1,
            Self::End(EndReason::Stopped) => 2,
            Self::End(EndReason::NotAllowed) => 3,
            Self::End(EndReason::Unpaired) => 4,
            Self::End(EndReason::Version) => 5,
            Self::End(EndReason::Failed) => 6,
            Self::NotPairing => 20,
            Self::WrongCode => 21,
            Self::Busy => 22,
            Self::Paired => 23,
            Self::Heard => 24,
        }
    }

    pub(crate) fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            1 => Self::End(EndReason::Closed),
            2 => Self::End(EndReason::Stopped),
            3 => Self::End(EndReason::NotAllowed),
            4 => Self::End(EndReason::Unpaired),
            5 => Self::End(EndReason::Version),
            6 => Self::End(EndReason::Failed),
            20 => Self::NotPairing,
            21 => Self::WrongCode,
            22 => Self::Busy,
            23 => Self::Paired,
            24 => Self::Heard,
            _ => return None,
        })
    }

    pub(crate) fn close(self, conn: &Connection) {
        conn.close(VarInt::from_u32(self.code()), b"");
    }

    /// What the other side closed the connection with, if it did.
    pub(crate) fn of(error: &ConnectionError) -> Option<Self> {
        if let ConnectionError::ApplicationClosed(close) = error {
            Self::from_code(close.error_code.into_inner())
        } else {
            None
        }
    }
}

/// Why a session's connection is gone, as the other side put it.
pub(crate) fn end_reason(error: &ConnectionError) -> EndReason {
    match Close::of(error) {
        Some(Close::End(reason)) => reason,
        Some(Close::NotPairing | Close::WrongCode | Close::Busy | Close::Paired | Close::Heard)
        | None => EndReason::Failed,
    }
}

/// A stream was given up. Numbers are part of the wire.
pub(crate) const RESET: VarInt = VarInt::from_u32(1);

/// Why a copy isn't on the clipboard of the device that it was sent to. That
/// device stops the stream with it. One that took the copy just lets go.
pub(crate) const COPY_REFUSED: VarInt = VarInt::from_u32(2);
pub(crate) const COPY_FAILED: VarInt = VarInt::from_u32(3);

pub(crate) async fn write_message<W, T>(to: &mut W, message: &T) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    write_bytes(to, &frame(message)?).await
}

pub(crate) async fn write_bytes<W>(to: &mut W, bytes: &[u8]) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin,
{
    to.write_all(bytes).await?;
    Ok(())
}

/// A message behind its length, ready to send.
pub(crate) fn frame<T: Serialize>(message: &T) -> Result<Vec<u8>, FrameError> {
    let mut bytes = Vec::new();
    farhand_proto::write_frame(&mut bytes, message, MAX_MESSAGE)?;
    Ok(bytes)
}

/// Not cancel safe: a message that is given up half-read leaves the stream
/// useless.
pub(crate) async fn read_message<R, T>(from: &mut R) -> Result<T, FrameError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let len = usize::try_from(from.read_u32_le().await?).unwrap_or(usize::MAX);
    if len > MAX_MESSAGE {
        return Err(FrameError::TooLarge(len));
    }
    let mut bytes = vec![0; len];
    from.read_exact(&mut bytes).await?;
    decode(&bytes)
}

/// Higher goes first: control and input, and files last.
pub(crate) fn priority(kind: StreamKind) -> i32 {
    match kind {
        StreamKind::Input => 5,
        StreamKind::Audio => 3,
        StreamKind::Video => 2,
        StreamKind::Clipboard => 1,
        StreamKind::CopiedFiles => 0,
        // A person waits for the list.
        StreamKind::Folder => -1,
        StreamKind::File => -2,
    }
}

pub(crate) const CONTROL_PRIORITY: i32 = 4;

pub(crate) async fn open_uni(
    conn: &Connection,
    kind: StreamKind,
) -> Result<SendStream, FrameError> {
    let mut stream = conn.open_uni().await.map_err(std::io::Error::from)?;
    start(&mut stream, kind).await?;
    Ok(stream)
}

pub(crate) async fn open_bi(
    conn: &Connection,
    kind: StreamKind,
) -> Result<(SendStream, RecvStream), FrameError> {
    let (mut send, recv) = conn.open_bi().await.map_err(std::io::Error::from)?;
    start(&mut send, kind).await?;
    Ok((send, recv))
}

async fn start(stream: &mut SendStream, kind: StreamKind) -> Result<(), FrameError> {
    // It fails only on a stream that is closed, and then writing says so.
    let _ = stream.set_priority(priority(kind));
    write_message(stream, &kind).await
}

/// Ends a stream so that what is still unsent is thrown away.
pub(crate) fn give_up(stream: &mut SendStream) {
    // An error says that it had ended already.
    let _ = stream.reset(RESET);
}

/// A message as it goes over the wire, for tests that pin it.
#[cfg(test)]
pub(crate) fn wire_bytes<T: Serialize>(message: &T) -> Vec<u8> {
    farhand_proto::encode(message).unwrap()
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
