//! H.264 and HEVC to pictures in main memory, on the graphics card if it can.

use std::os::raw::c_int;
use std::time::{Duration, Instant};

use farhand_platform::{Decoder, Error, Frame, Pixels, Result};
use farhand_proto::{Codec, VideoParams};
use ffmpeg_sys_next as ff;

use crate::annexb;
use crate::ff::{AvFrame, BufferRef, Context, Packet, check, non_null, quiet};
use crate::hardware;
use crate::order::Order;
use crate::pool::{PicturePool, finish};
use crate::scale::{Colours, Scaler, Side};

/// More threads than this wait for each other longer than they save.
const MOST_THREADS: usize = 8;
/// Twice an 8K screen. A stream that claims more gets no memory for it.
const MOST_PIXELS: i64 = 2 * 7680 * 4320;
/// How often to say again that a key frame is needed. Not with every picture,
/// because each time the viewer asks the other device for one.
const COMPLAIN_EVERY: Duration = Duration::from_millis(500);

/// A kind of graphics card decoder and the format its pictures come in.
type Card = (ff::AVHWDeviceType, ff::AVPixelFormat);

#[cfg(windows)]
const CARDS: &[Card] = &[(
    ff::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA,
    ff::AVPixelFormat::AV_PIX_FMT_D3D11,
)];
#[cfg(not(windows))]
const CARDS: &[Card] = &[
    (
        ff::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
        ff::AVPixelFormat::AV_PIX_FMT_VAAPI,
    ),
    (
        ff::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA,
        ff::AVPixelFormat::AV_PIX_FMT_CUDA,
    ),
];

struct Open {
    codec: Codec,
    context: Context,
    /// The format of pictures that are on a graphics card.
    on_card: Option<ff::AVPixelFormat>,
    order: Order,
    /// Pictures come out. From then on each that goes in brings one.
    flowing: bool,
}

/// Any size and codec, one after the other: each `configure` starts anew.
pub struct VideoDecoder {
    open: Option<Open>,
    /// Kept between streams, because opening a card is slow.
    card: Option<(BufferRef, Card)>,
    /// What the card turned out not to decode.
    refused: Vec<Codec>,
    packet: Packet,
    pool: Option<PicturePool>,
    scaler: Option<Scaler>,
    /// Nothing decodes until the next key frame.
    lost: bool,
    complained: Option<Instant>,
}

impl VideoDecoder {
    pub fn new() -> Result<Self> {
        quiet();
        let card = CARDS.iter().find_map(|&card| {
            let device = hardware::device(card.0, None).ok()?;
            Some((device, card))
        });
        Self::with(card)
    }

    /// Never uses the graphics card.
    pub fn software() -> Result<Self> {
        quiet();
        Self::with(None)
    }

    fn with(card: Option<(BufferRef, Card)>) -> Result<Self> {
        Ok(Self {
            open: None,
            card,
            refused: Vec::new(),
            packet: Packet::new()?,
            pool: None,
            scaler: None,
            lost: true,
            complained: None,
        })
    }

    /// Whether a graphics card decodes, as far as is known.
    pub fn on_graphics_card(&self) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.on_card.is_some())
    }

    fn start(&mut self, codec: Codec) -> Result<()> {
        let card = self
            .card
            .as_ref()
            .filter(|_| !self.refused.contains(&codec));
        self.open = Some(open(codec, card)?);
        self.lost = true;
        self.complained = None;
        Ok(())
    }

    /// A key picture needs nothing before it. If one fails, either the
    /// decoder is still upset by what came before, or its card can't do this
    /// stream, and then the processor can.
    fn start_over(&mut self, codec: Codec, picture: &[u8]) -> Result<Option<Frame>> {
        loop {
            self.start(codec)?;
            if let Some(open) = &mut self.open {
                open.order.follows(picture);
            }
            match self.try_decode(picture) {
                Ok(frame) => {
                    self.lost = false;
                    return Ok(frame);
                }
                Err(_) if self.on_graphics_card() => self.refused.push(codec),
                Err(_) => return self.complain(),
            }
        }
    }

    /// An error the first time and now and then, else nothing.
    fn complain(&mut self) -> Result<Option<Frame>> {
        self.lost = true;
        if self
            .complained
            .is_some_and(|at| at.elapsed() < COMPLAIN_EVERY)
        {
            return Ok(None);
        }
        self.complained = Some(Instant::now());
        Err(Error::Lost("the picture needs a fresh start".into()))
    }

    fn try_decode(&mut self, picture: &[u8]) -> Result<Option<Frame>> {
        let Some(open) = &mut self.open else {
            return Err(Error::Failed("no video stream has started".into()));
        };
        self.packet.fill(picture)?;
        let mut frame = AvFrame::new()?;
        // SAFETY: the decoder is open, and packet and frame are valid. FFmpeg
        // copies or counts what it keeps of them.
        unsafe {
            check(
                ff::avcodec_send_packet(open.context.as_ptr(), self.packet.as_ptr()),
                "decode the picture",
            )?;
            let code = ff::avcodec_receive_frame(open.context.as_ptr(), frame.as_ptr());
            if code == ff::AVERROR(ff::EAGAIN) {
                // Before the first it may only be collecting. After it, the
                // decoder passed over a picture that later ones build on.
                if open.flowing {
                    return Err(Error::Failed("the decoder skipped a picture".into()));
                }
                return Ok(None);
            }
            check(code, "decode the picture")?;
        }
        open.flowing = true;
        let raw = frame.get();
        if raw.decode_error_flags != 0 || raw.flags & ff::AV_FRAME_FLAG_CORRUPT as c_int != 0 {
            return Err(Error::Failed("the picture is damaged".into()));
        }
        if open
            .on_card
            .is_some_and(|format| raw.format == format as c_int)
        {
            let (width, height) = (raw.width as u32, raw.height as u32);
            let format = ff::AVPixelFormat::AV_PIX_FMT_NV12;
            let copy = room(&mut self.pool, format, width, height)?;
            hardware::copy(&frame, &copy)?;
            // The tags say how to read the colours, and don't come along.
            // SAFETY: both frames are valid.
            unsafe {
                check(
                    ff::av_frame_copy_props(copy.as_ptr(), frame.as_ptr()),
                    "copy it",
                )?
            };
            frame = copy;
            if colours(frame.get()) == Colours::VIDEO {
                return shown(frame).map(Some);
            }
            return self.bring_out(frame, format).map(Some);
        }
        if open.on_card.is_some() {
            return Err(Error::Unsupported("the card can't decode this".into()));
        }
        let format = open.context.get().pix_fmt;
        self.bring_out(frame, format).map(Some)
    }

    /// To what [`farhand_platform::PixelFormat`] promises, in memory that
    /// the decoder doesn't use.
    fn bring_out(&mut self, frame: AvFrame, format: ff::AVPixelFormat) -> Result<Frame> {
        let raw = frame.get();
        let (width, height) = (raw.width as u32, raw.height as u32);
        let i420 = ff::AVPixelFormat::AV_PIX_FMT_YUV420P;
        let mut to = room(&mut self.pool, i420, width, height)?;
        if format == i420 && colours(raw) == Colours::VIDEO {
            // SAFETY: both frames are valid, with one format and size.
            let code = unsafe { ff::av_frame_copy(to.as_ptr(), frame.as_ptr()) };
            check(code, "copy the picture")?;
            return shown(to);
        }
        let from = Side {
            format,
            width,
            height,
            colours: colours(raw),
        };
        let wanted = Side {
            format: i420,
            width,
            height,
            colours: Colours::VIDEO,
        };
        let scaler = match &mut self.scaler {
            Some(scaler) if scaler.from == from && scaler.to == wanted => scaler,
            slot => slot.insert(Scaler::new(from, wanted)?),
        };
        scaler.run(&frame, &mut to)?;
        shown(to)
    }
}

impl Decoder for VideoDecoder {
    fn configure(&mut self, params: &VideoParams) -> Result<()> {
        self.start(params.codec)
    }

    fn decode(&mut self, picture: &[u8]) -> Result<Option<Frame>> {
        let Some(open) = &mut self.open else {
            return Err(Error::Failed("no video stream has started".into()));
        };
        let codec = open.codec;
        let Some(seen) = annexb::look(codec, picture) else {
            return self.complain();
        };
        let key = seen.key && seen.parameters;
        if self.lost && !key {
            return self.complain();
        }
        if self.lost {
            // SAFETY: the decoder is open. It forgets the broken stream.
            unsafe { ff::avcodec_flush_buffers(open.context.as_ptr()) };
            // FFmpeg 9.1 may still hand out a damaged HEVC picture from before.
            let old = AvFrame::new()?;
            // SAFETY: the decoder is open, and the frame is valid.
            while unsafe { ff::avcodec_receive_frame(open.context.as_ptr(), old.as_ptr()) } == 0 {}
            open.flowing = false;
        }
        if !open.order.follows(picture) {
            return self.complain();
        }
        match self.try_decode(picture) {
            Ok(frame) => {
                self.lost = false;
                self.complained = None;
                Ok(frame)
            }
            Err(_) if key => self.start_over(codec, picture),
            Err(_) => self.complain(),
        }
    }
}

fn open(codec: Codec, card: Option<&(BufferRef, Card)>) -> Result<Open> {
    let id = match codec {
        Codec::H264 => ff::AVCodecID::AV_CODEC_ID_H264,
        Codec::Hevc => ff::AVCodecID::AV_CODEC_ID_HEVC,
    };
    // SAFETY: looks a number up.
    let found = unsafe { ff::avcodec_find_decoder(id) };
    let found = non_null(
        found.cast_mut(),
        "find a video decoder in this build of FFmpeg",
    )?;
    let mut context = Context::new(found.as_ptr())?;
    let card = card.filter(|(_, (kind, format))| supports(found.as_ptr(), *kind, *format));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MOST_THREADS));
    let raw = context.get_mut();
    raw.max_pixels = MOST_PIXELS;
    // Damaged pictures come out marked, instead of not at all.
    raw.flags |= (ff::AV_CODEC_FLAG_LOW_DELAY | ff::AV_CODEC_FLAG_OUTPUT_CORRUPT) as c_int;
    // Without this FFmpeg skips what it can't decode, or paints over it, and
    // says that all is well.
    raw.err_recognition |= ff::AV_EF_EXPLODE as c_int;
    // Threads that each take a picture would hold that many back.
    raw.thread_type = ff::FF_THREAD_SLICE as c_int;
    raw.thread_count = if card.is_some() { 1 } else { threads as c_int };
    if let Some((device, (_, format))) = card {
        raw.hw_device_ctx = device.give();
        // `pick` finds it there. The value itself, not an address.
        raw.opaque = std::ptr::without_provenance_mut(*format as c_int as usize);
        raw.get_format = Some(pick);
    }
    context.open("start the video decoder")?;
    Ok(Open {
        codec,
        context,
        on_card: card.map(|(_, (_, format))| *format),
        order: Order::new(codec),
        flowing: false,
    })
}

fn supports(
    codec: *const ff::AVCodec,
    kind: ff::AVHWDeviceType,
    format: ff::AVPixelFormat,
) -> bool {
    (0..)
        // SAFETY: `codec` is one of FFmpeg's; it answers null after the last.
        .map(|i| unsafe { ff::avcodec_get_hw_config(codec, i).as_ref() })
        .take_while(Option::is_some)
        .flatten()
        .any(|config| {
            config.device_type == kind
                && config.pix_fmt == format
                && config.methods & ff::AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX as c_int != 0
        })
}

/// Called by the decoder with the formats it can give for a stream, the card's
/// among them only if the card can. The last one is always in main memory.
unsafe extern "C" fn pick(
    context: *mut ff::AVCodecContext,
    mut formats: *const ff::AVPixelFormat,
) -> ff::AVPixelFormat {
    // SAFETY: FFmpeg gives its own context, whose `opaque` was set in `open`,
    // and a list that AV_PIX_FMT_NONE ends.
    unsafe {
        let wanted = (*context).opaque.addr() as c_int;
        let mut last = ff::AVPixelFormat::AV_PIX_FMT_NONE;
        while *formats != ff::AVPixelFormat::AV_PIX_FMT_NONE {
            last = *formats;
            if last as c_int == wanted {
                break;
            }
            formats = formats.add(1);
        }
        last
    }
}

/// Room for such a picture. The pool changes when the pictures do.
fn room(
    slot: &mut Option<PicturePool>,
    format: ff::AVPixelFormat,
    width: u32,
    height: u32,
) -> Result<AvFrame> {
    if let Some(pool) = slot
        .as_ref()
        .filter(|pool| pool.holds(format, width, height))
    {
        return pool.get();
    }
    slot.insert(PicturePool::new(format, width, height)?).get()
}

/// How a decoded picture is tagged. What isn't said is taken to be ours.
fn colours(frame: &ff::AVFrame) -> Colours {
    use ff::AVColorSpace::{AVCOL_SPC_BT470BG, AVCOL_SPC_SMPTE170M};
    let old = [AVCOL_SPC_BT470BG, AVCOL_SPC_SMPTE170M].contains(&frame.colorspace);
    Colours {
        matrix: if old {
            ff::SWS_CS_ITU601
        } else {
            ff::SWS_CS_ITU709
        },
        full_range: frame.color_range == ff::AVColorRange::AVCOL_RANGE_JPEG,
    }
}

fn shown(frame: AvFrame) -> Result<Frame> {
    let (width, height) = (frame.get().width as u32, frame.get().height as u32);
    Ok(Frame {
        captured: Instant::now(),
        width,
        height,
        pixels: Pixels::Cpu(finish(frame)?),
    })
}
