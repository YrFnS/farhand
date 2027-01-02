//! This device's place on the network: one UDP port, for everything.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use farhand_proto::DeviceId;
use iroh::address_lookup::{DnsAddressLookup, PkarrPublisher, PkarrResolver};
use iroh::endpoint::{
    AckFrequencyConfig, BindOpts, Builder, Connection, PortmapperConfig, QuicTransportConfig,
    VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, NetReportConfig, SecretKey};

use crate::congestion::{ShortQueues, quickest};
use crate::kind::Kind;
use crate::pairing::link::PairingLink;
use crate::settings_check::relay_url;
use crate::wire::Close;
use crate::{Error, RelayMode, Result, Settings, addresses, identity};

/// A connection that says nothing for this long is gone.
pub(crate) const SILENCE: Duration = Duration::from_secs(5);
const KEEP_ALIVE: Duration = Duration::from_secs(1);
/// Whatever a silent viewer holds down is let go of after this long, while
/// its connection may still come back. Three of its signs of life are missing
/// then, so a slow line alone isn't enough.
pub(crate) const HELD_FOR: Duration = Duration::from_millis(1500);

/// With another way to the same device, one that is silent for this long is
/// left for it. The last way is never left, so this ends nothing. It is short
/// because what was under way is sent again only some three round trips later,
/// and QUIC may take the silence itself for the last of them.
const WAY_SILENCE: Duration = Duration::from_secs(2);
const WAY_KEEP_ALIVE: Duration = Duration::from_millis(500);

/// What one stream may have on its way: enough for 100 Mbps over 150 ms.
const STREAM_WINDOW: u32 = 2 * 1024 * 1024;
/// More than all streams together can fill, so a file that waits never keeps
/// input or a picture from being written.
const SEND_WINDOW: u64 = 64 * 1024 * 1024;

/// How long the other end may wait before it confirms a lone packet, such as a
/// click. QUIC's own 25 ms would be added to every wait for one that got lost.
const ANSWER_WITHIN: Duration = Duration::from_millis(3);

/// Streams the other side may open before it is let in: the first one.
const FIRST_STREAMS: u32 = 1;

/// The last word on how the network is set up. Only tests have one, for a
/// relay with a certificate that nobody else trusts.
pub(crate) type Adjust = fn(Builder) -> Builder;

pub(crate) async fn bind(
    key: SecretKey,
    settings: &Settings,
    kind: Kind,
    adjust: Adjust,
) -> Result<Endpoint> {
    match try_bind(key.clone(), settings, settings.port, kind, adjust).await {
        Ok(endpoint) => Ok(endpoint),
        // Most likely the port is taken, and any other works as well.
        Err(_) if settings.port != 0 => try_bind(key, settings, 0, kind, adjust).await,
        Err(error) => Err(error),
    }
}

async fn try_bind(
    key: SecretKey,
    settings: &Settings,
    port: u16,
    kind: Kind,
    adjust: Adjust,
) -> Result<Endpoint> {
    let failed = |error: &dyn std::fmt::Display| Error::Network(error.to_string());
    let builder = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(kind.alpns())
        .transport_config(transport())
        // Nothing here is worth a second connection's secrets lying around.
        .max_tls_tickets(0)
        .bind_addr(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
        .map_err(|error| failed(&error))?
        // Some systems have no IPv6 at all.
        .bind_addr_with_opts(
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)),
            BindOpts::default().set_is_required(false),
        )
        .map_err(|error| failed(&error))?;
    let endpoint = adjust(outside(builder, &settings.relay)?)
        .bind()
        .await
        .map_err(|error| failed(&error))?;
    Ok(endpoint)
}

/// The one it got, which may not be the one it was to have.
pub(crate) fn port(endpoint: &Endpoint) -> Option<u16> {
    endpoint.bound_sockets().first().map(SocketAddr::port)
}

/// Everything that talks to a server is in here, and `Off` leaves it all out.
fn outside(builder: Builder, relay: &RelayMode) -> Result<Builder> {
    // The library would ask public name servers where the system's own don't
    // answer. Nobody picked those.
    let names = iroh::dns::DnsResolver::builder().disable_fallback();
    Ok(match relay {
        RelayMode::Off => builder
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_address_lookup()
            .portmapper_config(PortmapperConfig::Disabled)
            .net_report_config(NetReportConfig::minimal())
            // It knows no name server, so it can ask none.
            .dns_resolver(names.build()),
        RelayMode::Public => builder
            .relay_mode(iroh::RelayMode::Default)
            .address_lookup(PkarrPublisher::n0_dns())
            .address_lookup(PkarrResolver::n0_dns())
            .address_lookup(DnsAddressLookup::n0_dns())
            .dns_resolver(names.with_system_defaults().build()),
        // Paired devices tell each other which relays they wait at, so nobody
        // has to look that up and no other server is needed.
        RelayMode::Own(_) => builder
            .relay_mode(iroh::RelayMode::custom(own_relays(relay)?))
            .dns_resolver(names.with_system_defaults().build()),
    })
}

/// The relays that the settings name.
pub(crate) fn own_relays(relay: &RelayMode) -> Result<Vec<iroh::RelayUrl>> {
    match relay {
        RelayMode::Off | RelayMode::Public => Ok(Vec::new()),
        RelayMode::Own(urls) => urls.iter().map(|url| relay_url(url)).collect(),
    }
}

/// Whether the person picked the server at `url`. One that only a link from
/// somewhere else names is never contacted.
fn is_picked(url: &iroh::RelayUrl, relay: &RelayMode) -> bool {
    match relay {
        RelayMode::Off => false,
        RelayMode::Public => iroh::RelayMode::Default.relay_map().contains(url),
        RelayMode::Own(_) => own_relays(relay).is_ok_and(|own| own.contains(url)),
    }
}

fn transport() -> QuicTransportConfig {
    // Both ends are asked for this, and a lost packet is sent again after so
    // much less.
    let mut answers = AckFrequencyConfig::default();
    answers.max_ack_delay(Some(ANSWER_WITHIN));
    QuicTransportConfig::builder()
        .ack_frequency_config(Some(answers))
        .max_idle_timeout(Some(
            SILENCE
                .try_into()
                .expect("a few seconds fit into the wire's number"),
        ))
        .keep_alive_interval(KEEP_ALIVE)
        .default_path_max_idle_timeout(WAY_SILENCE)
        .default_path_keep_alive_interval(WAY_KEEP_ALIVE)
        .max_concurrent_bidi_streams(VarInt::from_u32(FIRST_STREAMS))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .send_window(SEND_WINDOW)
        .datagram_receive_buffer_size(None)
        .congestion_controller_factory(Arc::new(ShortQueues::default()))
        .build()
}

/// The streams a device may have open once it is let in.
pub(crate) fn allow_streams(conn: &Connection, uni: u32, bi: u32) {
    conn.set_max_concurrent_uni_streams(VarInt::from_u32(uni));
    conn.set_max_concurrent_bi_streams(VarInt::from_u32(bi));
}

/// Where this device can be reached at this moment. The system is asked each
/// time, because on Android nobody tells iroh when the network changes. What
/// iroh knows on top is the address outside, where a relay told it.
pub(crate) fn own_addresses(endpoint: &Endpoint) -> Vec<SocketAddr> {
    let sockets = endpoint.bound_sockets();
    let ips = if_addrs::get_if_addrs().unwrap_or_default();
    let here = ips.iter().flat_map(|interface| {
        let ip = interface.ip();
        let sockets = sockets.iter();
        sockets
            .filter(move |socket| socket.is_ipv4() == ip.is_ipv4())
            .map(move |socket| SocketAddr::new(ip, socket.port()))
    });
    let addresses = addresses::best(here.chain(endpoint.addr().ip_addrs().copied()));
    #[cfg(test)]
    if addresses.is_empty() {
        // Wine may show no network at all, and still have one.
        return sockets
            .iter()
            .filter(|socket| socket.is_ipv4())
            .map(|socket| SocketAddr::from((Ipv4Addr::LOCALHOST, socket.port())))
            .collect();
    }
    addresses
}

/// Whether this device itself is at that address, and no router that it is
/// behind.
pub(crate) fn is_own(endpoint: &Endpoint, address: SocketAddr) -> bool {
    let sockets = endpoint.bound_sockets();
    let ips = if_addrs::get_if_addrs().unwrap_or_default();
    sockets.iter().any(|socket| socket.port() == address.port())
        && ips.iter().any(|interface| interface.ip() == address.ip())
}

/// Everything there is to try for reaching a device. `theirs` are the relays
/// it said it waits at. A device whose relay is off contacts none of them.
pub(crate) fn address(
    id: DeviceId,
    direct: impl IntoIterator<Item = SocketAddr>,
    relay: &RelayMode,
    theirs: &[String],
) -> Result<EndpointAddr> {
    let address = direct.into_iter().fold(
        EndpointAddr::new(identity::endpoint_id(id)?),
        EndpointAddr::with_ip_addr,
    );
    let theirs = theirs
        .iter()
        .filter(|_| *relay != RelayMode::Off)
        .filter_map(|url| relay_url(url).ok());
    Ok(own_relays(relay)?
        .into_iter()
        .chain(theirs)
        .fold(address, EndpointAddr::with_relay_url))
}

/// Where a pairing link leads. Anyone can write one, so it is held to the
/// same as an address from anywhere else, and names no server of its own.
pub(crate) fn address_in(link: &PairingLink, relay: &RelayMode) -> Result<EndpointAddr> {
    let direct = addresses::best(link.addresses.iter().copied());
    let address = address(link.id, direct, relay, &[]).map_err(|_| Error::BadLink)?;
    let named = link.relay.iter().filter(|url| is_picked(url, relay));
    Ok(named.cloned().fold(address, EndpointAddr::with_relay_url))
}

pub(crate) async fn connect(
    endpoint: &Endpoint,
    address: EndpointAddr,
    alpn: &[u8],
    time: Duration,
) -> Result<Connection, ConnectFailed> {
    match tokio::time::timeout(time, endpoint.connect(address, alpn)).await {
        Ok(Ok(conn)) => Ok(conn),
        Ok(Err(error)) => Err(ConnectFailed(closed_by(&error))),
        Err(_) => Err(ConnectFailed(None)),
    }
}

/// The device wasn't there, or it hung up, which may come with a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConnectFailed(pub Option<Close>);

fn closed_by(error: &(dyn std::error::Error + 'static)) -> Option<Close> {
    let mut next = Some(error);
    while let Some(error) = next {
        if let Some(error) = error.downcast_ref::<iroh::endpoint::ConnectionError>() {
            return Close::of(error);
        }
        next = error.source();
    }
    None
}

/// The addresses a connection really uses, the one in use first.
pub(crate) fn remote_addresses(conn: &Connection) -> Vec<SocketAddr> {
    let paths = conn.paths();
    let mut addresses: Vec<(bool, SocketAddr)> = paths
        .iter()
        .filter_map(|path| {
            if let iroh::TransportAddr::Ip(address) = path.remote_addr() {
                Some((!path.is_selected(), *address))
            } else {
                None
            }
        })
        .collect();
    addresses.sort_unstable();
    addresses.into_iter().map(|(_, address)| address).collect()
}

/// The way that a connection takes now.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Route {
    /// As it is lately.
    pub round_trip: Duration,
    /// As short as it ever was. It tells how far away the other device is.
    pub quickest: Duration,
    pub relayed: bool,
}

pub(crate) fn route(conn: &Connection) -> Option<Route> {
    let paths = conn.paths();
    let path = paths
        .iter()
        .find(|path| path.is_selected())
        .or_else(|| paths.iter().next())?;
    let round_trip = path.rtt();
    let quickest = conn.congestion_state(path.id()).and_then(quickest);
    Some(Route {
        round_trip,
        quickest: quickest.unwrap_or(round_trip).min(round_trip),
        relayed: path.is_relay(),
    })
}

/// Counts what the other side confirmed having received. It stands still
/// while nothing gets through.
pub(crate) fn confirmations(conn: &Connection) -> u64 {
    let stats = conn.stats();
    stats.frame_rx.acks + stats.frame_rx.path_acks
}

#[cfg(test)]
#[path = "endpoint_tests.rs"]
mod tests;
