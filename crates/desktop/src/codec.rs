//! From packets to pictures and sound. The only file that knows
//! `farhand-media`.

use farhand_platform::{Decoder, Result};
use farhand_proto::Codec;

/// Adds one packet's samples (left, right, left, right) to the end.
pub type DecodeSound = Box<dyn FnMut(&[u8], &mut Vec<f32>) -> Result<()> + Send>;

/// Which formats this PC can show, in the order that `wanted` has. FFmpeg
/// decodes both without help from a graphics card.
pub fn decodable(wanted: &[Codec]) -> Vec<Codec> {
    wanted.to_vec()
}

#[cfg(not(feature = "demo"))]
mod made {
    use farhand_media::{OpusDecoder, VideoDecoder};

    use super::{DecodeSound, Decoder, Result};

    pub fn pictures() -> Result<Box<dyn Decoder>> {
        Ok(Box::new(VideoDecoder::new()?))
    }

    pub fn sound() -> Result<DecodeSound> {
        let mut decoder = OpusDecoder::new()?;
        Ok(Box::new(move |packet, samples| {
            samples.extend(decoder.decode(packet));
            Ok(())
        }))
    }
}

#[cfg(feature = "demo")]
mod made {
    use super::{DecodeSound, Decoder, Result};
    use crate::net::demo_picture::TestDecoder;

    pub fn pictures() -> Result<Box<dyn Decoder>> {
        Ok(Box::new(TestDecoder::default()))
    }

    /// A quiet tone, 10 ms for each packet.
    pub fn sound() -> Result<DecodeSound> {
        let mut turn = 0.0_f32;
        Ok(Box::new(move |_packet, samples| {
            for _ in 0..480 {
                turn = (turn + 440.0 / 48_000.0).fract();
                let sample = (turn * std::f32::consts::TAU).sin() * 0.03;
                samples.extend([sample, sample]);
            }
            Ok(())
        }))
    }
}

/// Called on the thread that will use it.
pub fn pictures() -> Result<Box<dyn Decoder>> {
    made::pictures()
}

pub fn sound() -> Result<DecodeSound> {
    made::sound()
}
