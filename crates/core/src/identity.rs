//! This device's private key: the one thing that proves who it is.

use std::path::Path;

use farhand_proto::DeviceId;
use iroh::SecretKey;

use crate::util::random;
use crate::{Error, Result, disk};

const FILE: &str = "key";

/// Reads the key, or makes one at the first start. A key that makes no sense
/// is an error: a new one in its place would lose every pairing without a
/// word.
pub(crate) fn load(data_dir: &Path) -> Result<SecretKey> {
    let path = data_dir.join(FILE);
    if let Some(bytes) = disk::read(&path)? {
        return parse(&bytes).ok_or_else(|| {
            disk::storage(&path)(std::io::Error::other(
                "the file with this device's key is damaged. Put back a copy, or delete the file \
                 to start over as a new device and pair again",
            ))
        });
    }
    let key = SecretKey::from_bytes(&random()?);
    disk::replace(&path, format(&key).as_bytes())?;
    Ok(key)
}

/// Two lines: the private key, and the public one to notice damage by.
fn format(key: &SecretKey) -> String {
    format!("{}\n{}\n", DeviceId(key.to_bytes()), device_id(key))
}

fn parse(bytes: &[u8]) -> Option<SecretKey> {
    let mut lines = std::str::from_utf8(bytes).ok()?.lines();
    let secret: DeviceId = lines.next()?.parse().ok()?;
    let public: DeviceId = lines.next()?.parse().ok()?;
    let key = SecretKey::from_bytes(&secret.0);
    (lines.next().is_none() && device_id(&key) == public).then_some(key)
}

pub(crate) fn device_id(key: &SecretKey) -> DeviceId {
    DeviceId(*key.public().as_bytes())
}

/// The other way round. Not every 32 bytes are a key.
pub(crate) fn endpoint_id(id: DeviceId) -> Result<iroh::EndpointId> {
    iroh::EndpointId::from_bytes(&id.0).map_err(|_| Error::NotPaired)
}

#[cfg(test)]
#[path = "identity_tests.rs"]
mod tests;
