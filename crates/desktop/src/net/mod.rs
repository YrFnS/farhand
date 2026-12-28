//! The network, as this app uses it: the core's node or, in a `demo` build,
//! a pretend one. Nothing else in the app knows which it is.

use std::sync::Arc;

use farhand_core::{
    ApprovalId, Browser, Files, Folder, NearbyDevice, Node, NodeConfig, PairedDevice, PairingOffer,
    Result, SessionId, Settings, TransferId, Viewer, ViewerEvents,
};
use farhand_proto::{DeviceId, InputEvent, PowerAct, Rights, VideoRequest};

#[cfg(feature = "demo")]
pub mod demo;
#[cfg(feature = "demo")]
mod demo_files;
#[cfg(feature = "demo")]
pub mod demo_picture;
#[cfg(feature = "demo")]
mod demo_viewer;

pub enum Net {
    Node(Node),
    #[cfg(feature = "demo")]
    Demo(demo::Demo),
}

pub enum Peer {
    Viewer(Viewer),
    #[cfg(feature = "demo")]
    Demo(demo_viewer::DemoViewer),
}

/// Looking through another device's files.
pub enum Look {
    Browser(Browser),
    #[cfg(feature = "demo")]
    Demo(demo_files::DemoFiles),
}

/// One call, passed on to whichever it is.
macro_rules! pass {
    ($self:ident, $real:ident, $name:ident($($arg:expr),*)) => {
        match $self {
            Self::$real(real) => real.$name($($arg),*),
            #[cfg(feature = "demo")]
            Self::Demo(demo) => demo.$name($($arg),*),
        }
    };
}

impl Net {
    pub fn start(config: NodeConfig, demo: bool) -> Result<Self> {
        #[cfg(feature = "demo")]
        if demo {
            return Ok(Self::Demo(demo::Demo::start(config)));
        }
        let _ = demo;
        Node::start(config).map(Self::Node)
    }

    pub fn id(&self) -> DeviceId {
        pass!(self, Node, id())
    }

    pub fn settings(&self) -> Settings {
        pass!(self, Node, settings())
    }

    pub fn set_settings(&self, settings: Settings) -> Result<bool> {
        pass!(self, Node, set_settings(settings))
    }

    pub fn open_pairing(&self) -> Result<PairingOffer> {
        pass!(self, Node, open_pairing())
    }

    pub fn close_pairing(&self) {
        pass!(self, Node, close_pairing());
    }

    pub fn pair_with_link(&self, link: &str) -> Result<()> {
        pass!(self, Node, pair_with_link(link))
    }

    pub fn pair_with_code(&self, device: DeviceId, code: &str) -> Result<()> {
        pass!(self, Node, pair_with_code(device, code))
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        pass!(self, Node, nearby())
    }

    pub fn devices(&self) -> Vec<PairedDevice> {
        pass!(self, Node, devices())
    }

    pub fn set_rights(&self, device: DeviceId, rights: Rights) -> Result<()> {
        pass!(self, Node, set_rights(device, rights))
    }

    /// An error while another device has its hands on this one.
    #[cfg(windows)]
    pub fn may_give(&self) -> Result<()> {
        pass!(self, Node, may_give())
    }

    pub fn rename(&self, device: DeviceId, name: &str) -> Result<()> {
        pass!(self, Node, rename(device, name))
    }

    pub fn unpair(&self, device: DeviceId) -> Result<()> {
        pass!(self, Node, unpair(device))
    }

    pub fn wake(&self, device: DeviceId) -> Result<()> {
        pass!(self, Node, wake(device))
    }

    pub fn answer(&self, id: ApprovalId, yes: bool) {
        pass!(self, Node, answer(id, yes));
    }

    pub fn connect(&self, device: DeviceId, events: Arc<dyn ViewerEvents>) -> Result<Peer> {
        match self {
            Self::Node(node) => node.connect(device, events).map(Peer::Viewer),
            #[cfg(feature = "demo")]
            Self::Demo(demo) => demo.connect(device, events).map(Peer::Demo),
        }
    }

    pub fn end(&self, session: SessionId) {
        pass!(self, Node, end(session));
    }

    pub fn stop_all(&self) {
        pass!(self, Node, stop_all());
    }

    pub fn browse(&self, device: DeviceId) -> Result<Look> {
        match self {
            Self::Node(node) => node.browse(device).map(Look::Browser),
            #[cfg(feature = "demo")]
            Self::Demo(demo) => Ok(Look::Demo(demo_files::DemoFiles::new(demo, device))),
        }
    }

    pub fn send(&self, device: DeviceId, files: Files) -> Result<Vec<TransferId>> {
        pass!(self, Node, send(device, files))
    }

    pub fn send_again(&self, transfer: TransferId) -> Result<TransferId> {
        pass!(self, Node, send_again(transfer))
    }

    pub fn cancel_transfer(&self, transfer: TransferId) {
        pass!(self, Node, cancel_transfer(transfer));
    }
}

impl Look {
    /// These two wait for the other device.
    pub fn list(&self, path: &str) -> Result<Folder> {
        pass!(self, Browser, list(path))
    }

    pub fn fetch(&self, paths: Vec<String>) -> Result<u32> {
        pass!(self, Browser, fetch(paths))
    }
}

impl Peer {
    pub fn id(&self) -> SessionId {
        pass!(self, Viewer, id())
    }

    pub fn start_video(&self, request: VideoRequest) -> Result<()> {
        pass!(self, Viewer, start_video(request))
    }

    pub fn request_key_frame(&self) {
        pass!(self, Viewer, request_key_frame());
    }

    pub fn shown(&self, seq: u64) {
        pass!(self, Viewer, shown(seq));
    }

    pub fn set_audio(&self, on: bool) {
        pass!(self, Viewer, set_audio(on));
    }

    pub fn set_pointer_apart(&self, apart: bool) {
        pass!(self, Viewer, set_pointer_apart(apart));
    }

    pub fn pick_files(&self) {
        pass!(self, Viewer, pick_files());
    }

    pub fn power(&self, act: PowerAct) {
        pass!(self, Viewer, power(act));
    }

    pub fn set_dark_screen(&self, on: bool) {
        pass!(self, Viewer, set_dark_screen(on));
    }

    pub fn input(&self, event: InputEvent) {
        pass!(self, Viewer, input(event));
    }

    pub fn end(&self) {
        pass!(self, Viewer, end());
    }
}
