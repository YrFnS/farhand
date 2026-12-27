//! What an app holds on to while it looks at another device.

use std::sync::Arc;

use farhand_proto::{InputEvent, PowerAct, ScreenShape, VideoRequest, ViewerMessage};

use crate::session::handle::ViewerHandle;
use crate::{Result, SessionId};

/// A session this device looks through. Dropping it ends the session.
pub struct Viewer {
    pub(crate) handle: Arc<ViewerHandle>,
}

impl Viewer {
    pub fn id(&self) -> SessionId {
        self.handle.id
    }

    /// Also changes the screen or the size while a picture runs.
    pub fn start_video(&self, request: VideoRequest) -> Result<()> {
        self.handle.tell(ViewerMessage::StartVideo(request))
    }

    pub fn stop_video(&self) {
        let _ = self.handle.tell(ViewerMessage::StopVideo);
    }

    /// The decoder lost its place.
    pub fn request_key_frame(&self) {
        let _ = self.handle.tell(ViewerMessage::KeyFrame);
    }

    /// The picture with this number is on the screen, for the stats.
    pub fn shown(&self, seq: u64) {
        self.handle.shown(seq);
    }

    pub fn set_audio(&self, on: bool) {
        self.handle.set_audio(on);
    }

    /// Whether this device draws the pointer, so that pictures lack it.
    pub fn set_pointer_apart(&self, apart: bool) {
        let _ = self.handle.tell(ViewerMessage::PointerApart(apart));
    }

    /// Asks for a screen in this device's own shape, or for none any more.
    /// [`crate::ViewerEvents::own_screen`] tells what came of it.
    pub fn set_own_screen(&self, shape: Option<ScreenShape>) {
        let _ = self.handle.tell(ViewerMessage::OwnScreen(shape));
    }

    /// Whether the other device's own screens show nothing to whoever is in
    /// front of them. It locks itself when the session ends.
    /// [`crate::ViewerEvents::dark_screen`] tells what came of it.
    pub fn set_dark_screen(&self, on: bool) {
        let _ = self.handle.tell(ViewerMessage::DarkScreen(on));
    }

    /// Opens the other device's own window to pick files in. What is picked
    /// there comes here like any file.
    pub fn pick_files(&self) {
        let _ = self.handle.tell(ViewerMessage::PickFiles);
    }

    /// Puts the other device to sleep or starts it again.
    pub fn power(&self, act: PowerAct) {
        let _ = self.handle.tell(ViewerMessage::Power(act));
    }

    /// Never waits. Moves that pile up are joined into the last one.
    pub fn input(&self, event: InputEvent) {
        self.handle.input(event);
    }

    pub fn end(&self) {
        self.handle.end();
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.handle.end();
    }
}
