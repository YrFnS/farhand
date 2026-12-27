use serde::{Deserialize, Serialize};

use crate::{
    AudioParams, DeviceInfo, PointerLook, PointerPicture, Reach, Rights, Screen, ScreenId,
    ScreenShape, VideoParams, VideoRequest,
};

/// The first message on every stream but the control stream, which is the
/// first one the viewer opens. The order here is the order of importance:
/// input is sent before everything, files after everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StreamKind {
    /// Viewer to host: `InputEvent` messages.
    Input,
    /// Host to viewer: Opus packets, each one message.
    Audio,
    /// Host to viewer: `VideoParams`, then a `PacketHeader` and its bytes for
    /// each picture. A new stream replaces the one before it.
    Video,
    /// Either way: one `ClipboardContent`, then the end.
    Clipboard,
    /// Either way: `CopiedFiles` and their bytes, then the end.
    CopiedFiles,
    /// Either way: `FileOffer`, back `FileAnswer`, the bytes, back
    /// `FileOutcome`.
    File,
    /// Both ways: one `FolderAsk`, then the `FolderAnswer`s to it.
    Folder,
}

/// Viewer to host, on the control stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ViewerMessage {
    /// Always the first.
    Hello {
        protocol: u16,
        info: DeviceInfo,
    },
    StartVideo(VideoRequest),
    StopVideo,
    /// The decoder lost its place.
    KeyFrame,
    /// A picture arrived whole. The host sends the next only when few are
    /// unanswered.
    Received {
        seq: u64,
    },
    StartAudio,
    StopAudio,
    /// The viewer's clock, sent back untouched in `Pong`.
    Ping {
        viewer_us: u64,
    },
    Bye,
    /// Right after the welcome, and again when it changes.
    Reach(Reach),
    /// Whether the viewer draws the pointer itself, so that it is where the
    /// hand is at once. Pictures then come without it. They have it until the
    /// first of these.
    PointerApart(bool),
    /// Asks for a screen of the viewer's own, for another shape of it, or
    /// for none any more. The host takes it away when the session ends.
    OwnScreen(Option<ScreenShape>),
    /// Opens the host's own window to pick files in, for someone who sees
    /// that screen and may press there. What is picked is sent here.
    PickFiles,
    Power(PowerAct),
    /// Whether the host's own screens show nothing to whoever is in front of
    /// them, while this viewer goes on seeing them. When the session ends the
    /// host locks itself and lights them again.
    DarkScreen(bool),
}

/// What a viewer can do to a PC as a whole. Locking it is a `SystemKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerAct {
    Sleep,
    Restart,
}

/// Host to viewer, on the control stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HostMessage {
    /// Answers `Hello`. The rights may change later, in either direction.
    Welcome {
        protocol: u16,
        info: DeviceInfo,
        rights: Rights,
        screens: Vec<Screen>,
    },
    Screens(Vec<Screen>),
    Rights(Rights),
    /// The picture is about to change shape. The same goes ahead of the
    /// packets on the video stream.
    Video(VideoParams),
    /// The picture stopped or couldn't start, and why, in words for people.
    VideoStopped {
        screen: ScreenId,
        reason: String,
    },
    Audio(AudioParams),
    AudioStopped {
        reason: String,
    },
    Pong {
        viewer_us: u64,
        host_us: u64,
    },
    /// Something the viewer asked for was refused or failed.
    Refused {
        reason: String,
    },
    End(EndReason),
    /// Right after the welcome, and again when it changes.
    Reach(Reach),
    /// Only to a viewer that draws the pointer, and only from a system that
    /// says what it looks like.
    Pointer(PointerLook),
    /// Which of the screens is the viewer's own. The first one, with none,
    /// comes right after the welcome, and only from a host that can make one.
    OwnScreen(Option<ScreenId>),
    /// In place of `Pointer`, from a system that only shows it.
    PointerPicture(PointerPicture),
    /// Whether they are dark now, because this viewer asked for it. The first
    /// one comes right after the welcome, and only from a host that has a way.
    DarkScreen(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndReason {
    /// The other side said goodbye.
    Closed,
    /// Someone at the controlled device stopped it.
    Stopped,
    /// Nobody was there to say yes, or they said no.
    NotAllowed,
    /// The pairing was removed.
    Unpaired,
    /// The two sides run versions that can't talk.
    Version,
    Failed,
}
