//! A connection for a few files or one copy, where no session is open.

use std::sync::Arc;

use farhand_proto::{DeviceId, EndReason, PointerLook, PointerPicture, ScreenId};

use super::handle::{Progress, ViewerHandle};
use super::{Session, viewer};
use crate::ViewerEvents;
use crate::shared::Shared;

/// An open session with the device, or a new one, which `own` then holds.
pub(crate) async fn connection(
    shared: &Arc<Shared>,
    device: DeviceId,
    own: &mut Option<Arc<ViewerHandle>>,
    last: Option<&Session>,
) -> Result<Arc<Session>, &'static str> {
    if let Some(session) = shared.sessions.open_with(device) {
        return Ok(session);
    }
    // Someone who ended the session on purpose doesn't want a new one for
    // the rest.
    if let Some(last) = last.filter(|last| last.stop.is_cancelled())
        && matches!(
            last.reason(),
            EndReason::Stopped | EndReason::NotAllowed | EndReason::Unpaired
        )
    {
        return Err(explain(last.reason()));
    }
    let handle = viewer::start(shared, device, Arc::new(NobodyLooks))
        .map_err(|_| "This device is out of threads.")?;
    let mut progress = handle.progress.subscribe();
    *own = Some(handle);
    let settled = progress
        .wait_for(|progress| !matches!(progress, Progress::Calling))
        .await
        .map(|progress| progress.clone());
    match settled {
        Ok(Progress::Open(session)) => Ok(session),
        Ok(Progress::Over(reason)) => Err(explain(reason)),
        Ok(Progress::Calling) | Err(_) => Err("The connection ended at once."),
    }
}

fn explain(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Closed | EndReason::Failed => {
            "The other device can't be reached. Check that it is on, and on the same network or \
             VPN."
        }
        EndReason::Stopped => "Someone at the other device stopped it.",
        EndReason::NotAllowed => "Nobody at the other device said yes.",
        EndReason::Unpaired => "The two devices aren't paired any more. Pair them again.",
        EndReason::Version => "The other device runs a different version of farhand. Update both.",
    }
}

/// Such a connection has no window.
struct NobodyLooks;

impl ViewerEvents for NobodyLooks {
    fn welcome(
        &self,
        _: &farhand_proto::DeviceInfo,
        _: &farhand_proto::Rights,
        _: &[farhand_proto::Screen],
    ) {
    }
    fn screens(&self, _: &[farhand_proto::Screen]) {}
    fn rights(&self, _: &farhand_proto::Rights) {}
    fn video(&self, _: &farhand_proto::VideoParams) {}
    fn picture(&self, _: &farhand_proto::PacketHeader, _: &[u8]) {}
    fn video_stopped(&self, _: &str) {}
    fn audio(&self, _: &farhand_proto::AudioParams) {}
    fn audio_packet(&self, _: &[u8]) {}
    fn audio_stopped(&self, _: &str) {}
    fn pointer(&self, _: PointerLook) {}
    fn pointer_picture(&self, _: &PointerPicture) {}
    fn own_screen(&self, _: Option<ScreenId>) {}
    fn dark_screen(&self, _: bool) {}
    fn stats(&self, _: &crate::Stats) {}
    fn refused(&self, _: &str) {}
    fn ended(&self, _: EndReason) {}
}
