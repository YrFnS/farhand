use std::sync::{Arc, Mutex};

use farhand_proto::{FrameError, PacketHeader, VideoParams, ViewerMessage};
use iroh::endpoint::RecvStream;
use tokio::sync::mpsc;

use super::MAX_PICTURE;
use crate::session::heard;
use crate::stats::Meter;
use crate::util::lock;
use crate::wire::read_message;

/// For the viewer's picture thread, in order.
pub(crate) enum PictureCall {
    Params(VideoParams),
    Picture(PacketHeader, Vec<u8>),
}

pub(crate) struct VideoIn {
    /// Video streams, in the order the host opened them.
    pub streams: mpsc::Receiver<RecvStream>,
    /// Holds one picture. While the app is busy with the one before it, the
    /// next goes unanswered, and so the host takes no more.
    pub calls: mpsc::Sender<PictureCall>,
    pub control: mpsc::Sender<ViewerMessage>,
    pub meter: Arc<Mutex<Meter>>,
}

/// The host broke the rules of the stream.
#[derive(Debug)]
pub(crate) struct Broken;

/// How one stream came to its end.
enum Over {
    /// The host opened a newer one.
    Replaced(RecvStream),
    Finished,
    /// The app or the session doesn't listen any more.
    Closed,
}

impl VideoIn {
    /// Reads pictures until the session ends, always from the newest stream.
    pub(crate) async fn run(mut self) -> Result<(), Broken> {
        let mut next = self.streams.recv().await;
        while let Some(stream) = next {
            next = match self.read(stream).await? {
                Over::Replaced(newer) => Some(newer),
                Over::Finished => self.streams.recv().await,
                Over::Closed => None,
            };
        }
        Ok(())
    }

    async fn read(&mut self, mut stream: RecvStream) -> Result<Over, Broken> {
        let params: VideoParams = tokio::select! {
            biased;
            Some(newer) = self.streams.recv() => return Ok(Over::Replaced(newer)),
            params = read_message(&mut stream) => match params {
                Ok(params) if heard::is_video(&params) => params,
                Ok(_) => return Err(Broken),
                Err(error) => return finished(&error),
            },
        };
        lock(&self.meter).new_stream();
        if self.calls.send(PictureCall::Params(params)).await.is_err() {
            return Ok(Over::Closed);
        }
        let mut expected = 0;
        loop {
            let picture = tokio::select! {
                biased;
                Some(newer) = self.streams.recv() => return Ok(Over::Replaced(newer)),
                picture = read_picture(&mut stream) => picture,
            };
            let (header, bytes) = match picture {
                Ok(picture) => picture,
                Err(error) => return finished(&error),
            };
            if header.seq != expected || (expected == 0 && !header.key) {
                return Err(Broken);
            }
            expected += 1;
            lock(&self.meter).arrived(&header, bytes.len());
            let seq = header.seq;
            let taken = self.calls.send(PictureCall::Picture(header, bytes)).await;
            let answered = self.control.send(ViewerMessage::Received { seq }).await;
            if taken.is_err() || answered.is_err() {
                return Ok(Over::Closed);
            }
        }
    }
}

/// A stream may end or be given up at any point. Only a message that makes no
/// sense is wrong.
fn finished(error: &FrameError) -> Result<Over, Broken> {
    match error {
        FrameError::Io(_) => Ok(Over::Finished),
        FrameError::TooLarge(_) | FrameError::Malformed(_) => Err(Broken),
    }
}

async fn read_picture(stream: &mut RecvStream) -> Result<(PacketHeader, Vec<u8>), FrameError> {
    let header: PacketHeader = read_message(stream).await?;
    let len = usize::try_from(header.len).unwrap_or(usize::MAX);
    if len > MAX_PICTURE {
        return Err(FrameError::TooLarge(len));
    }
    let mut bytes = vec![0; len];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(|error| FrameError::Io(std::io::Error::other(error)))?;
    Ok((header, bytes))
}
