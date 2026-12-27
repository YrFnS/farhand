use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{
    PointerLook, PointerPicture, PowerAct, Screen, ScreenId, ScreenShape, VideoParams,
    VideoRequest, WakeTarget,
};

use crate::{AudioSource, Clipboard, EncodedPicture, Error, Frame, InputSink, Result};

/// A device that can be controlled. The defaults are a device that can't,
/// which only looks at others.
pub trait HostBackend: Send + Sync {
    fn screens(&self) -> Result<Vec<Screen>> {
        Ok(Vec::new())
    }

    /// Starts sending a screen. Called on the thread that will read it.
    fn open_video(&self, _request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        Err(Error::Unsupported(
            "this device can't share its screen".into(),
        ))
    }

    /// Whether only one `VideoSource` of a screen can be open at a time.
    fn shows_a_screen_once(&self) -> bool {
        false
    }

    /// Whether `shape_screen` has a chance here.
    fn makes_screens(&self) -> bool {
        false
    }

    /// Adds a screen in this shape for the one who looks, and brings the
    /// person's windows there. There is one at most, and another call gives
    /// it another shape. After an error there is none any more.
    ///
    /// It has to go also when this program crashes.
    fn shape_screen(&self, _shape: &ScreenShape) -> Result<ScreenId> {
        Err(Error::Unsupported(
            "this device can't add a screen for you. A PC with Hyprland can".into(),
        ))
    }

    /// Takes the added screen away, and puts everything back.
    fn remove_screen(&self) {}

    /// Whether `darken` has a chance here.
    fn darkens(&self) -> bool {
        false
    }

    /// Shows nothing on any screen to whoever is in front of this device,
    /// while what `open_video` gives stays as it is. Asked for once at a
    /// time.
    ///
    /// The screens must never stay dark without this program, also when it
    /// crashes. `on_light` hears why when they light up by themselves.
    fn darken(&self, _on_light: OnLight) -> Result<Box<dyn Darkness>> {
        Err(Error::Unsupported(
            "this device can't make its screen dark".into(),
        ))
    }

    /// Called on the thread that will feed it.
    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        Err(Error::Unsupported("this device can't be controlled".into()))
    }

    /// Whether to call `open_input` as soon as a device may control this one,
    /// and not with its first event. On a desktop without a mouse the
    /// programs learn of ours only once it is there, and would miss a click
    /// that comes along with it.
    fn opens_input_early(&self) -> bool {
        false
    }

    /// What the pointer looks like now. `None` where the system doesn't say.
    /// Asked for many times a second.
    fn pointer_shape(&self) -> Option<PointerShape> {
        None
    }

    /// Where the pointer is, in any unit: only whether it moved matters.
    /// `None` where the system doesn't say.
    fn pointer_at(&self) -> Option<(i32, i32)> {
        None
    }

    /// The sound the device plays, not its microphone.
    fn open_audio(&self) -> Result<Box<dyn AudioSource>> {
        Err(Error::Unsupported(
            "this device can't share its sound".into(),
        ))
    }

    fn clipboard(&self) -> Option<Arc<dyn Clipboard>> {
        None
    }

    /// Puts the device to sleep or starts it again, as the person's own menu
    /// does.
    fn power(&self, _act: PowerAct) -> Result<()> {
        Err(Error::Unsupported(
            "this device can't be put to sleep or started again from afar".into(),
        ))
    }

    /// Where a device that may browse finds this one's files, such as the
    /// disks and the person's own folder. It gets no further than what is in
    /// them. The error says what is missing here.
    fn places(&self) -> Result<Vec<Place>> {
        Err(Error::Unsupported(
            "this device can't show its files".into(),
        ))
    }

    /// The network cards that a sleeping device listens on, with the
    /// networks they are in now. None for a device that can't be woken.
    fn wake_targets(&self) -> Vec<WakeTarget> {
        Vec::new()
    }
}

/// Called from any thread, once at most.
pub type OnLight = Box<dyn FnOnce(Error) + Send>;

/// Screens that are dark. Dropping it locks the device and then lights them.
pub trait Darkness: Send {
    /// Lights them for someone who goes on, and locks nothing.
    fn light(self: Box<Self>);
}

/// What a pointer looks like, as far as the system says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointerShape {
    Look(PointerLook),
    Picture(Arc<PointerPicture>),
}

/// A folder to start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// For people.
    pub name: String,
    pub path: PathBuf,
}

/// Encoded pictures of one screen. A PC joins a [`ScreenCapture`] and an
/// `Encoder` to make one; Android's encoder is fed by the system itself.
pub trait VideoSource {
    /// What the pictures are now. It changes when a phone turns or a monitor
    /// changes mode, and the first picture after that is a key frame.
    fn params(&self) -> VideoParams;

    /// The next picture, or `None` when nothing changed for `timeout`.
    ///
    /// Called only when the viewer is ready for one, so a source that takes
    /// pictures on demand must take it now, not hand over one it kept.
    fn next(&mut self, timeout: Duration) -> Result<Option<EncodedPicture>>;

    /// The next picture is to be a key frame, even if nothing changed.
    fn request_key_frame(&mut self);

    fn set_bitrate(&mut self, kbps: u32);

    /// The viewer has fallen behind, or caught up. A source that can't take
    /// pictures on demand stops encoding meanwhile, so that none are dropped.
    fn set_paused(&mut self, _paused: bool) {}

    /// Whether the pointer is in the pictures, which it is until this says
    /// otherwise. A phone has none.
    fn set_pointer(&mut self, _shown: bool) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    pub screen: ScreenId,
    pub max_fps: u16,
}

/// Raw pictures of one screen.
pub trait ScreenCapture {
    /// The size of the next picture, as far as is known.
    fn size(&self) -> (u32, u32);

    /// The next changed picture, or `None` when nothing changed for
    /// `timeout`. The first call always gives one.
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>>;

    /// Whether the pointer is drawn into the pictures, which it is until this
    /// says otherwise. A change gives a new picture, even of a still screen.
    fn set_pointer(&mut self, shown: bool);
}
