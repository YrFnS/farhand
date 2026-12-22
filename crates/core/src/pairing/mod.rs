//! How two devices come to trust each other.
//!
//! The device that offers shows a link as a QR code, with a random 128-bit
//! secret in it, and a separate code of 8 digits to type. The device that
//! joins connects with [`ALPN_PAIR`](farhand_proto::ALPN_PAIR) and proves that
//! it knows one of the two. Both run the same protocol, on the one stream that
//! the joining device opens. Messages are framed as everywhere (`wire.rs`).
//!
//! ```text
//! joining device                                  offering device
//!   Start { protocol, by, exchange }  ------------>
//!                                     <------------  Reply { exchange }
//!   Proof(joiner)                     ------------>  checks it, or counts a
//!                                                    wrong try and hangs up
//!   checks it                         <------------  Proof(offerer)
//!   DeviceInfo, Reach                 ------------>  saves the pairing
//!   saves the pairing                 <------------  DeviceInfo, Reach
//!   closes with `Paired`              ------------>
//! ```
//!
//! `exchange` is SPAKE2 over Ed25519 with the secret or the code as the
//! password and both public keys, each with its role, as the identities. It
//! gives both sides a key that is the same only if the password was. `by` says
//! which password it is, and it goes into the password too, so that one can't
//! pass as the other.
//!
//! Each proof is BLAKE3's key derivation, with a text of its own for each
//! role, over that key and 32 bytes exported from the TLS session underneath
//! (RFC 5705). So a proof is good for this one connection between these two
//! keys, and someone in between who passes messages on gains nothing: TLS
//! already ends at the wrong key, and then no proof matches.
//!
//! Whoever tries a wrong password learns that it was wrong, and nothing to
//! test other passwords against later: SPAKE2 allows one guess for each run.
//! The joining device proves itself first, so even that answer costs a try.
//! Three wrong tries burn the offer, and so do success and time. With 10^8
//! codes, a guesser's chance is 3 in 100 million for each offer. Only one
//! device is served at a time, so tries can't overlap.
//!
//! Nothing is saved before both proofs were checked.

pub(crate) mod exchange;
pub(crate) mod link;
mod offer;
mod run;

pub(crate) use offer::Offers;
pub(crate) use run::{answer, join};
