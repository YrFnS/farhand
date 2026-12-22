//! A real relay server, in the test's own process.

use std::net::SocketAddr;
use std::sync::Arc;

use farhand_proto::DeviceId;
use iroh_relay::server::{
    Access, AccessControl, ClientRequest, DynAccessControl, QuicConfig, RelayConfig, Server,
    ServerConfig,
};
#[cfg(target_os = "linux")]
use iroh_relay::server::{CertConfig, TlsConfig, testing};
use tokio::runtime::Runtime;

pub(super) struct Relay {
    runtime: Runtime,
    server: Option<Server>,
    pub url: String,
}

/// Lets in only these, as the server's own list does.
#[derive(Debug)]
struct Only(Vec<DeviceId>);

impl AccessControl for Only {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        if self
            .0
            .contains(&DeviceId(*request.endpoint_id().as_bytes()))
        {
            Access::Allow
        } else {
            Access::Deny { reason: None }
        }
    }
}

impl Relay {
    /// Without a certificate, on this computer alone.
    pub(super) fn plain() -> Self {
        Self::start(RelayConfig::new(([127, 0, 0, 1], 0)), None)
    }

    pub(super) fn only_for(devices: Vec<DeviceId>) -> Self {
        let mut config = RelayConfig::new(([127, 0, 0, 1], 0));
        config.access = Arc::new(Only(devices)) as Arc<dyn DynAccessControl>;
        Self::start(config, None)
    }

    #[cfg(target_os = "linux")]
    /// As the owner's: with a certificate, which nobody trusts, and with the
    /// port that tells devices their address outside.
    pub(super) fn whole(ip: [u8; 4], https: u16) -> Self {
        let (_, server_config) = testing::self_signed_tls_certs_and_config();
        let mut config = RelayConfig::new((ip, 80));
        let cert = CertConfig::Manual { server_config };
        config.tls = Some(TlsConfig::new((ip, https), cert));
        let quic = iroh_relay::defaults::DEFAULT_RELAY_QUIC_PORT;
        Self::start(config, Some(QuicConfig::new((ip, quic))))
    }

    fn start(relay: RelayConfig, quic: Option<QuicConfig>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let mut config = ServerConfig::default();
        config.relay = Some(relay);
        config.quic = quic;
        let server = runtime.block_on(Server::spawn(config)).unwrap();
        let url = |scheme: &str, address: SocketAddr| format!("{scheme}://{address}/");
        let url = server.https_addr().map_or_else(
            || url("http", server.http_addr().unwrap()),
            |address| url("https", address),
        );
        Self {
            runtime,
            server: Some(server),
            url,
        }
    }
}

#[cfg(target_os = "linux")]
impl Relay {
    pub(super) fn block_on<T>(&self, work: impl Future<Output = T>) -> T {
        self.runtime.block_on(work)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            let _ = self.runtime.block_on(server.shutdown());
        }
    }
}
