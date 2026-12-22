use farhand_proto::{DeviceId, FrameError, PROTOCOL};
use serde::{Deserialize, Serialize};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::wire::{read_message, write_message};

/// Which of the two passwords is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum By {
    /// The secret in the link.
    Link,
    /// The digits typed by hand.
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Start {
    pub protocol: u16,
    pub by: By,
    pub exchange: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Reply {
    pub exchange: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Proof(pub [u8; 32]);

/// What the proofs hold only for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Binding {
    pub joiner: DeviceId,
    pub offerer: DeviceId,
    /// Exported from the TLS session.
    pub session: [u8; 32],
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ExchangeError {
    #[error("the code is wrong")]
    Wrong,
    #[error("the other device runs a version that can't talk to this one")]
    Version,
    /// The offer was closed in the meantime.
    #[error("pairing isn't open any more")]
    Closed,
    #[error(transparent)]
    Io(#[from] FrameError),
}

const JOINER_PROOF: &str = "farhand pairing 1: the joining device's proof";
const OFFERER_PROOF: &str = "farhand pairing 1: the offering device's proof";

/// The joining side, up to the point where both have proven themselves.
pub(crate) async fn join<W, R>(
    to: &mut W,
    from: &mut R,
    by: By,
    password: &[u8],
    binding: &Binding,
) -> Result<(), ExchangeError>
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    let (joiner, offerer) = identities(binding);
    let (state, exchange) =
        Spake2::<Ed25519Group>::start_a(&spake_password(by, password), &joiner, &offerer);
    let start = Start {
        protocol: PROTOCOL,
        by,
        exchange,
    };
    write_message(to, &start).await?;
    let reply: Reply = read_message(from).await?;
    let proofs = Proofs::new(state, &reply.exchange, binding)?;
    write_message(to, &Proof(*proofs.joiner.as_bytes())).await?;
    let Proof(proof) = read_message(from).await?;
    check(proofs.offerer, proof)
}

/// The offering side. `accept` runs once the other side has proven itself,
/// before this side does: it uses the offer up, and says no when there is
/// none any more.
pub(crate) async fn offer<W, R>(
    to: &mut W,
    from: &mut R,
    password: impl FnOnce(By) -> Vec<u8>,
    binding: &Binding,
    accept: impl FnOnce() -> bool,
) -> Result<(), ExchangeError>
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    let start: Start = read_message(from).await?;
    if start.protocol != PROTOCOL {
        return Err(ExchangeError::Version);
    }
    let (joiner, offerer) = identities(binding);
    let password = spake_password(start.by, &password(start.by));
    let (state, exchange) = Spake2::<Ed25519Group>::start_b(&password, &joiner, &offerer);
    let proofs = Proofs::new(state, &start.exchange, binding)?;
    write_message(to, &Reply { exchange }).await?;
    let Proof(proof) = read_message(from).await?;
    check(proofs.joiner, proof)?;
    if !accept() {
        return Err(ExchangeError::Closed);
    }
    write_message(to, &Proof(*proofs.offerer.as_bytes())).await?;
    Ok(())
}

struct Proofs {
    joiner: blake3::Hash,
    offerer: blake3::Hash,
}

impl Proofs {
    fn new(
        state: Spake2<Ed25519Group>,
        theirs: &[u8],
        binding: &Binding,
    ) -> Result<Self, ExchangeError> {
        // It refuses what isn't a message of the other role at all. That is
        // as wrong as any other wrong try.
        let key = state.finish(theirs).map_err(|_| ExchangeError::Wrong)?;
        // Both parts have a fixed length, so they can't run into each other.
        let material = [&key[..], &binding.session[..]].concat();
        let derive = |context| blake3::Hash::from_bytes(blake3::derive_key(context, &material));
        Ok(Self {
            joiner: derive(JOINER_PROOF),
            offerer: derive(OFFERER_PROOF),
        })
    }
}

/// Takes the same time wherever the first difference is, as every comparison
/// of `blake3::Hash` does.
fn check(expected: blake3::Hash, proof: [u8; 32]) -> Result<(), ExchangeError> {
    if expected == blake3::Hash::from_bytes(proof) {
        Ok(())
    } else {
        Err(ExchangeError::Wrong)
    }
}

fn identities(binding: &Binding) -> (Identity, Identity) {
    let identity =
        |role: &[u8], id: DeviceId| Identity::new(&[role, b" farhand pairing 1 ", &id.0].concat());
    (
        identity(b"joiner", binding.joiner),
        identity(b"offerer", binding.offerer),
    )
}

fn spake_password(by: By, password: &[u8]) -> Password {
    let kind: &[u8] = match by {
        By::Link => b"link ",
        By::Code => b"code ",
    };
    Password::new([kind, password].concat())
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;
