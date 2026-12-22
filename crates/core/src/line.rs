use std::time::Duration;

use iroh::endpoint::Connection;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::clock::Clock;

/// The network, for a media thread that isn't one of the runtime's own.
#[derive(Clone)]
pub(crate) struct Line {
    pub conn: Connection,
    pub runtime: Handle,
    pub clock: Clock,
    /// The session has ended.
    pub stop: CancellationToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendFailed {
    /// The network took nothing for too long. The stream is useless now.
    Stalled,
    /// The connection or the session has ended.
    Ended,
}

impl Line {
    pub(crate) fn wait<T, E>(
        &self,
        time: Duration,
        work: impl Future<Output = Result<T, E>>,
    ) -> Result<T, SendFailed> {
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                () = self.stop.cancelled() => Err(SendFailed::Ended),
                result = tokio::time::timeout(time, work) => match result {
                    Ok(Ok(value)) => Ok(value),
                    // The viewer never refuses a stream on its own, so an
                    // error means that the connection is gone.
                    Ok(Err(_)) => Err(SendFailed::Ended),
                    Err(_) => Err(SendFailed::Stalled),
                },
            }
        })
    }
}
