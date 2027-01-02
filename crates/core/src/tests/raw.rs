//! A device that doesn't play by the rules: the network without the core.

use std::net::SocketAddr;
use std::time::Duration;

use farhand_proto::{
    DeviceId, DeviceInfo, HostMessage, PROTOCOL, PacketHeader, Platform, StreamKind, VideoParams,
    ViewerMessage,
};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, SecretKey};
use tokio::runtime::Runtime;

use super::log::PATIENCE;
use super::setup::Device;
use crate::Settings;
use crate::endpoint;
use crate::kind::Kind;
use crate::shared::Shared;
use crate::wire::{read_message, write_message};

pub(super) fn addresses(device: &Device) -> Vec<SocketAddr> {
    listens_at(device.node.shared())
}

pub(super) fn listens_at(shared: &Shared) -> Vec<SocketAddr> {
    let addresses = endpoint::own_addresses(&shared.endpoint);
    assert!(!addresses.is_empty(), "this machine has no address at all");
    addresses
}

pub(super) struct Caller {
    pub runtime: Runtime,
    endpoint: Endpoint,
    host: iroh::EndpointAddr,
}

impl Caller {
    pub(super) fn new(key: [u8; 32], host: &Device) -> Self {
        Self::of(key, host.node.shared())
    }

    /// One that calls whoever this is, a door too.
    pub(super) fn of(key: [u8; 32], host: &Shared) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        // The same transport as the real one, but for what it lets the host
        // open.
        let settings = Settings {
            port: 0,
            ..Settings::default()
        };
        let endpoint = runtime
            .block_on(endpoint::bind(
                SecretKey::from_bytes(&key),
                &settings,
                Kind::Device,
                |b| b,
            ))
            .unwrap();
        Self {
            runtime,
            endpoint,
            host: endpoint::address(host.id, listens_at(host), &crate::RelayMode::Off, &[])
                .unwrap(),
        }
    }

    /// One that knows a single address of the host. The host counts wrong
    /// calls for each address that they come from.
    pub(super) fn at_one_address(key: [u8; 32], host: &Device) -> Self {
        let mut caller = Self::new(key, host);
        let one = [addresses(host)[0]];
        caller.host = endpoint::address(host.id(), one, &crate::RelayMode::Off, &[]).unwrap();
        caller
    }

    /// One that the host has on its list.
    pub(super) fn paired(host: &Device) -> Self {
        let caller = Self::new([42; 32], host);
        host.node.shared().store.pair(caller.id(), &info()).unwrap();
        caller
    }

    pub(super) fn id(&self) -> DeviceId {
        DeviceId(*self.endpoint.id().as_bytes())
    }

    pub(super) fn block_on<T>(&self, work: impl Future<Output = T>) -> T {
        self.runtime.block_on(work)
    }

    pub(super) async fn call(&self, alpn: &[u8]) -> Connection {
        self.try_call(alpn).await.unwrap()
    }

    pub(super) async fn try_call(&self, alpn: &[u8]) -> Option<Connection> {
        self.endpoint.connect(self.host.clone(), alpn).await.ok()
    }

    /// Calls a device at an address where it may not be.
    pub(super) async fn call_at(&self, id: DeviceId, at: SocketAddr) -> Option<Connection> {
        let address = endpoint::address(id, [at], &crate::RelayMode::Off, &[]).unwrap();
        self.endpoint
            .connect(address, farhand_proto::ALPN_SESSION)
            .await
            .ok()
    }

    /// Waits to be called itself, by the device that has it on its list, and
    /// reads the greeting.
    pub(super) async fn be_called(&self) -> Control {
        let incoming = tokio::time::timeout(PATIENCE, self.endpoint.accept()).await;
        let conn = incoming.unwrap().unwrap().await.unwrap();
        let (send, mut recv) = conn.accept_bi().await.unwrap();
        let _: ViewerMessage = read_message(&mut recv).await.unwrap();
        Control { conn, send, recv }
    }

    /// Where it can be called.
    pub(super) fn own_addresses(&self) -> Vec<SocketAddr> {
        endpoint::own_addresses(&self.endpoint)
    }

    /// Goes through the door properly.
    pub(super) async fn enter(&self) -> Control {
        let conn = self.call(farhand_proto::ALPN_SESSION).await;
        let (send, recv) = conn.open_bi().await.unwrap();
        let mut control = Control { conn, send, recv };
        control.tell(&hello(PROTOCOL)).await;
        let welcome = control.hear().await;
        assert!(matches!(welcome, HostMessage::Welcome { .. }));
        let reach = control.hear().await;
        assert!(matches!(reach, HostMessage::Reach(_)));
        endpoint::allow_streams(&control.conn, 8, 3);
        control
    }
}

pub(super) fn info() -> DeviceInfo {
    DeviceInfo {
        name: "raw".into(),
        platform: Platform::Linux,
        app_version: "0".into(),
    }
}

pub(super) fn hello(protocol: u16) -> ViewerMessage {
    ViewerMessage::Hello {
        protocol,
        info: info(),
    }
}

pub(super) struct Control {
    pub conn: Connection,
    pub send: SendStream,
    pub recv: RecvStream,
}

impl Control {
    pub(super) async fn tell(&mut self, message: &ViewerMessage) {
        write_message(&mut self.send, message).await.unwrap();
    }

    pub(super) async fn hear(&mut self) -> HostMessage {
        tokio::time::timeout(PATIENCE, read_message(&mut self.recv))
            .await
            .unwrap()
            .unwrap()
    }

    /// The next video stream, with its parameters read.
    pub(super) async fn video(&self) -> (RecvStream, VideoParams) {
        let work = async {
            let mut stream = self.conn.accept_uni().await.unwrap();
            let kind: StreamKind = read_message(&mut stream).await.unwrap();
            assert_eq!(kind, StreamKind::Video);
            let params = read_message(&mut stream).await.unwrap();
            (stream, params)
        };
        tokio::time::timeout(PATIENCE, work).await.unwrap()
    }
}

pub(super) async fn picture(stream: &mut RecvStream) -> Option<PacketHeader> {
    let header: PacketHeader = read_message(stream).await.ok()?;
    let mut bytes = vec![0; header.len as usize];
    stream.read_exact(&mut bytes).await.ok()?;
    Some(header)
}

/// What comes within `time`.
pub(super) async fn pictures_within(stream: &mut RecvStream, time: Duration) -> Vec<PacketHeader> {
    let mut pictures = Vec::new();
    let _ = tokio::time::timeout(time, async {
        while let Some(header) = picture(stream).await {
            pictures.push(header);
        }
    })
    .await;
    pictures
}
