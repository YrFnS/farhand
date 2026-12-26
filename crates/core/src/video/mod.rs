//! The picture, from the host's screen to the viewer's window.
//!
//! One video stream carries one [`VideoParams`](farhand_proto::VideoParams),
//! and then a [`PacketHeader`](farhand_proto::PacketHeader) followed by its
//! bytes for each picture, all of them of that shape and numbered from 0. When
//! the shape changes, or the network stalled and what is on its way is no
//! longer worth waiting for, the host opens a new stream that starts the same
//! way, with a key frame. So the parameters are only ever the first message of
//! a stream, and the reader never has to tell the two apart.
//!
//! The viewer reads the newest stream only and forgets the one before it, in
//! the middle of a picture if need be.

mod answers;
pub(crate) mod desk;
pub(crate) mod flow;
mod known;
pub(crate) mod looks;
pub(crate) mod pointer;
pub(crate) mod rate;
pub(crate) mod receive;
pub(crate) mod send;
mod stream;

/// The largest picture, checked on both sides before any memory is set
/// aside. A 4K key frame at the highest quality stays far below.
pub(crate) const MAX_PICTURE: usize = 8 * 1024 * 1024;
