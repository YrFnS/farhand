//! One encoder of FFmpeg's, set up so that nothing waits.

use std::os::raw::c_int;

use farhand_platform::{EncoderSetup, Error, Result};
use farhand_proto::Codec;
use ffmpeg_sys_next as ff;

use crate::annexb;
use crate::choice::{Choice, Feed};
use crate::ff::{AvFrame, BufferRef, Context, Packet, check, non_null};

const MOST_THREADS: usize = 8;

pub(crate) struct Coded {
    pub key: bool,
    /// The number that the picture went in with.
    pub number: i64,
    pub bytes: Vec<u8>,
}

pub(crate) struct OpenCodec {
    context: Context,
    packet: Packet,
    codec: Codec,
    fps: u16,
}

pub(crate) fn format_of(feed: Feed) -> ff::AVPixelFormat {
    match feed {
        Feed::Nv12 => ff::AVPixelFormat::AV_PIX_FMT_NV12,
        Feed::I420 => ff::AVPixelFormat::AV_PIX_FMT_YUV420P,
        Feed::Vaapi => ff::AVPixelFormat::AV_PIX_FMT_VAAPI,
        Feed::D3d11 => ff::AVPixelFormat::AV_PIX_FMT_D3D11,
        Feed::Qsv => ff::AVPixelFormat::AV_PIX_FMT_QSV,
    }
}

impl OpenCodec {
    /// `frames` is the pool that hardware pictures will come from.
    pub fn open(
        choice: &Choice,
        setup: &EncoderSetup,
        (width, height): (u32, u32),
        frames: Option<&BufferRef>,
    ) -> Result<Self> {
        let name = std::ffi::CString::new(choice.name)
            .map_err(|_| Error::Unsupported("no such encoder".into()))?;
        // SAFETY: `name` is a string.
        let found = unsafe { ff::avcodec_find_encoder_by_name(name.as_ptr()) };
        let found = non_null(found.cast_mut(), "find it in this build of FFmpeg")?;
        let mut context = Context::new(found.as_ptr())?;
        let fps = setup.fps.max(1);
        let raw = context.get_mut();
        raw.width = width as c_int;
        raw.height = height as c_int;
        raw.pix_fmt = format_of(choice.feed);
        // Pictures are numbered, not timed: the bitrate is shared out over
        // `fps` pictures a second and a screen that rests costs nothing.
        raw.time_base = ff::AVRational {
            num: 1,
            den: fps.into(),
        };
        raw.framerate = ff::AVRational {
            num: fps.into(),
            den: 1,
        };
        raw.gop_size = choice.key_every;
        raw.max_b_frames = 0;
        if choice.name == "libx264" {
            // Each thread takes a slice of the picture, and phones' decoders
            // slow down with many slices. To libx265 the same number means
            // whole pictures at once, which would hold them back.
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
            raw.thread_count = threads.min(MOST_THREADS) as c_int;
        }
        raw.flags |= ff::AV_CODEC_FLAG_LOW_DELAY as c_int;
        raw.color_range = ff::AVColorRange::AVCOL_RANGE_MPEG;
        raw.colorspace = ff::AVColorSpace::AVCOL_SPC_BT709;
        raw.color_primaries = ff::AVColorPrimaries::AVCOL_PRI_BT709;
        raw.color_trc = ff::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
        raw.chroma_sample_location = ff::AVChromaLocation::AVCHROMA_LOC_LEFT;
        if let Some(frames) = frames {
            raw.hw_frames_ctx = frames.give();
        }
        for (name, value) in choice.options {
            // What an option is called and takes depends on the version. The
            // trial picture shows whether the encoder works without it.
            context.option(name, value);
        }
        let mut codec = Self {
            context,
            packet: Packet::new()?,
            codec: choice.codec,
            fps,
        };
        codec.set_bitrate(setup.kbps);
        codec.context.open("start it")?;
        Ok(codec)
    }

    /// Before the encoder starts, or while it runs if it can do that.
    pub fn set_bitrate(&mut self, kbps: u32) {
        let bits = i64::from(kbps) * 1000;
        let raw = self.context.get_mut();
        raw.bit_rate = bits;
        raw.rc_max_rate = bits;
        // One picture's worth, so that none takes much longer to send than
        // the time until the next.
        let picture = bits / i64::from(self.fps);
        raw.rc_buffer_size = c_int::try_from(picture).unwrap_or(c_int::MAX);
    }

    /// `None` when the encoder keeps the picture for now.
    pub fn encode(&mut self, frame: &mut AvFrame, number: i64, key: bool) -> Result<Option<Coded>> {
        let raw = frame.get_mut();
        raw.pts = number;
        raw.pict_type = if key {
            ff::AVPictureType::AV_PICTURE_TYPE_I
        } else {
            ff::AVPictureType::AV_PICTURE_TYPE_NONE
        };
        // SAFETY: the encoder is open and the frame has its format and size;
        // FFmpeg takes references of its own.
        let code = unsafe { ff::avcodec_send_frame(self.context.as_ptr(), frame.as_ptr()) };
        check(code, "encode the picture")?;
        // SAFETY: the encoder is open and the packet valid; it is emptied
        // before it is filled.
        let code =
            unsafe { ff::avcodec_receive_packet(self.context.as_ptr(), self.packet.as_ptr()) };
        if code == ff::AVERROR(ff::EAGAIN) {
            return Ok(None);
        }
        check(code, "encode the picture")?;
        self.coded().map(Some)
    }

    fn coded(&self) -> Result<Coded> {
        let mut bytes = self.packet.bytes().to_vec();
        let seen = annexb::look(self.codec, &bytes)
            .ok_or_else(|| Error::Failed("the encoder's output isn't a picture".into()))?;
        if seen.key && !seen.parameters {
            let raw = self.context.get();
            let length = usize::try_from(raw.extradata_size).unwrap_or(0);
            if raw.extradata.is_null() || length == 0 {
                return Err(Error::Failed(
                    "the encoder leaves out what decoders need".into(),
                ));
            }
            // SAFETY: the encoder keeps `extradata_size` bytes there while it
            // is open.
            let sets = unsafe { std::slice::from_raw_parts(raw.extradata, length) };
            bytes.splice(0..0, sets.iter().copied());
            if !annexb::look(self.codec, &bytes).is_some_and(|all| all.parameters) {
                return Err(Error::Failed(
                    "the encoder leaves out what decoders need".into(),
                ));
            }
        }
        Ok(Coded {
            key: seen.key,
            number: self.packet.get().pts,
            bytes,
        })
    }
}

#[cfg(test)]
pub(crate) fn unknown_options(choice: &Choice) -> Option<Vec<&'static str>> {
    let name = std::ffi::CString::new(choice.name).unwrap();
    // SAFETY: `name` is a string.
    let found = unsafe { ff::avcodec_find_encoder_by_name(name.as_ptr()) };
    if found.is_null() {
        return None;
    }
    let mut context = Context::new(found).unwrap();
    let refused = choice
        .options
        .iter()
        .filter(|(name, value)| !context.option(name, value));
    Some(refused.map(|(name, _)| *name).collect())
}
