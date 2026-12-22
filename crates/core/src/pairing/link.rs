use std::net::SocketAddr;

use data_encoding::BASE64URL_NOPAD;
use farhand_proto::DeviceId;

use crate::{Error, Result};

/// What the QR code says: `farhand:pair?v=1&i=<key>&s=<secret>&a=<address>,…`
/// and `&r=<relay>` where there is one. The key and the secret are base64url.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PairingLink {
    pub id: DeviceId,
    pub secret: [u8; 16],
    pub addresses: Vec<SocketAddr>,
    pub relay: Option<iroh::RelayUrl>,
}

const START: &str = "farhand:pair?";
const VERSION: &str = "1";

impl PairingLink {
    pub(crate) fn format(&self) -> String {
        let addresses: Vec<String> = self.addresses.iter().map(ToString::to_string).collect();
        let mut link = format!(
            "{START}v={VERSION}&i={}&s={}&a={}",
            BASE64URL_NOPAD.encode(&self.id.0),
            BASE64URL_NOPAD.encode(&self.secret),
            addresses.join(",")
        );
        if let Some(relay) = &self.relay {
            link.push_str("&r=");
            for c in relay.as_str().chars() {
                match c {
                    '&' => link.push_str("%26"),
                    '%' => link.push_str("%25"),
                    c => link.push(c),
                }
            }
        }
        link
    }

    /// Fields that a later version adds are skipped.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        Self::read(text.trim()).ok_or(Error::BadLink)
    }

    fn read(text: &str) -> Option<Self> {
        let fields = text.strip_prefix(START)?;
        let get = |name: &str| {
            fields
                .split('&')
                .filter_map(|field| field.split_once('='))
                .find_map(|(key, value)| (key == name).then_some(value))
        };
        if get("v")? != VERSION {
            return None;
        }
        let addresses = get("a").unwrap_or_default();
        Some(Self {
            id: DeviceId(bytes(get("i")?)?),
            secret: bytes(get("s")?)?,
            // One that makes no sense doesn't spoil the others.
            addresses: addresses
                .split(',')
                .filter_map(|address| address.parse().ok())
                .take(16)
                .collect(),
            relay: match get("r") {
                Some(url) => Some(url.replace("%26", "&").replace("%25", "%").parse().ok()?),
                None => None,
            },
        })
    }
}

/// Whether there is a pairing link anywhere in `text`.
pub(crate) fn is_in(text: &str) -> bool {
    text.contains(START)
}

fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    BASE64URL_NOPAD
        .decode(text.as_bytes())
        .ok()?
        .try_into()
        .ok()
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
