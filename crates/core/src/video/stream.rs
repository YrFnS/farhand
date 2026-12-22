use std::time::{Duration, Instant};

use bytes::Bytes;
use farhand_platform::EncodedPicture;
use farhand_proto::{FrameError, PacketHeader, StreamKind, VideoParams};
use iroh::endpoint::SendStream;

use crate::line::{Line, SendFailed};
use crate::wire::{self, frame, give_up};

/// The host's end of one video stream, used from the video thread.
pub(crate) struct VideoOut {
    stream: SendStream,
    pub params: VideoParams,
    seq: u64,
}

impl VideoOut {
    pub(crate) fn open(
        line: &Line,
        params: VideoParams,
        time: Duration,
    ) -> Result<Self, SendFailed> {
        let stream = line.wait(time, async {
            let mut stream = wire::open_uni(&line.conn, StreamKind::Video).await?;
            wire::write_message(&mut stream, &params).await?;
            Ok::<_, FrameError>(stream)
        })?;
        Ok(Self {
            stream,
            params,
            seq: 0,
        })
    }

    /// The next picture's number.
    pub(crate) fn next(&self) -> u64 {
        self.seq
    }

    pub(crate) fn send(
        &mut self,
        line: &Line,
        picture: EncodedPicture,
        time: Duration,
    ) -> Result<(), SendFailed> {
        let header = PacketHeader {
            seq: self.seq,
            key: picture.key,
            captured_us: line.clock.at(picture.captured),
            encoded_us: line.clock.at(picture.encoded),
            sent_us: line.clock.at(Instant::now()),
            len: u32::try_from(picture.bytes.len()).map_err(|_| SendFailed::Stalled)?,
        };
        let header = frame(&header).map_err(|_| SendFailed::Ended)?;
        let mut chunks = [Bytes::from(header), Bytes::from(picture.bytes)];
        line.wait(time, self.stream.write_all_chunks(&mut chunks))?;
        self.seq += 1;
        Ok(())
    }

    /// What is on its way may still arrive.
    pub(crate) fn finish(mut self) {
        // An error says that it had ended already.
        let _ = self.stream.finish();
    }

    /// What is on its way is thrown away.
    pub(crate) fn drop_all(mut self) {
        give_up(&mut self.stream);
    }
}
