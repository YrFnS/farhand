use std::time::Instant;

use farhand_proto::{Codec, VideoParams};

use crate::{Frame, Result};

/// One picture as an Annex B stream. A key frame starts with its parameter
/// sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedPicture {
    pub key: bool,
    pub captured: Instant,
    pub encoded: Instant,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderSetup {
    pub codecs: Vec<Codec>,
    pub fit: Option<(u32, u32)>,
    pub fps: u16,
    pub kbps: u32,
}

/// No frame waits for a later one: a picture goes in and comes out.
pub trait Encoder {
    /// `None` when the encoder has nothing for this frame yet, which only
    /// its first few may cause.
    fn encode(&mut self, frame: &Frame, key: bool) -> Result<Option<EncodedPicture>>;

    fn set_bitrate(&mut self, kbps: u32);
}

pub trait Decoder {
    /// A new stream starts, with a key frame.
    fn configure(&mut self, params: &VideoParams) -> Result<()>;

    /// `captured` of the frame is when it left the decoder.
    fn decode(&mut self, picture: &[u8]) -> Result<Option<Frame>>;
}
