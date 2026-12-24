//! Which encoders to try, in which order, and how each is told not to wait.

use farhand_platform::Pixels;
use farhand_proto::Codec;

/// What an encoder is fed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Feed {
    /// Main memory.
    Nv12,
    I420,
    /// Linux: a VAAPI surface, uploaded or made from a DMA-BUF.
    Vaapi,
    /// Windows: a Direct3D 11 texture.
    D3d11,
    /// Windows: the same texture as Intel's library sees it.
    Qsv,
}

/// What a new bitrate costs while the encoder runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewRate {
    /// Nothing.
    Free,
    /// A key frame, though nobody asked for one.
    KeyFrame,
    /// A new encoder, and so a key frame too.
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Choice {
    pub name: &'static str,
    pub codec: Codec,
    pub feed: Feed,
    pub options: &'static [(&'static str, &'static str)],
    pub new_rate: NewRate,
    /// Pictures between key frames nobody asked for. "Never" where the
    /// encoder can count that far, else what fits in 16 bits.
    pub key_every: i32,
}

const NEVER: i32 = 1 << 30;
const RARELY: i32 = i16::MAX as i32;

const NVENC: &[(&str, &str)] = &[
    ("preset", "p3"),
    ("tune", "ull"),
    ("rc", "cbr"),
    ("zerolatency", "1"),
    ("delay", "0"),
    ("rc-lookahead", "0"),
    ("forced-idr", "1"),
];
// Older FFmpeg versions lack `latency`, `async_depth` and `forced_idr`. The
// first makes such an encoder a picture late, and then it isn't chosen.
const AMF: &[(&str, &str)] = &[
    ("usage", "ultralowlatency"),
    ("quality", "speed"),
    ("rc", "cbr"),
    ("latency", "1"),
    ("async_depth", "1"),
    ("preencode", "0"),
    ("filler_data", "0"),
    ("forced_idr", "1"),
];
// Only the HEVC one has a name for this.
const AMF_HEVC: &[(&str, &str)] = &[
    ("usage", "ultralowlatency"),
    ("quality", "speed"),
    ("rc", "cbr"),
    ("latency", "1"),
    ("async_depth", "1"),
    ("preencode", "0"),
    ("filler_data", "0"),
    ("forced_idr", "1"),
    ("header_insertion_mode", "idr"),
];
const QSV: &[(&str, &str)] = &[
    ("preset", "veryfast"),
    ("async_depth", "1"),
    ("low_delay_brc", "1"),
    ("look_ahead", "0"),
    ("scenario", "displayremoting"),
    ("forced_idr", "1"),
];
const VAAPI: &[(&str, &str)] = &[("async_depth", "1")];
// Newer Intel chips have only this one, older ones and AMD's only the other.
const VAAPI_LOW_POWER: &[(&str, &str)] = &[("async_depth", "1"), ("low_power", "1")];
const X264: &[(&str, &str)] = &[
    ("preset", "superfast"),
    ("tune", "zerolatency"),
    ("forced-idr", "1"),
    ("x264-params", "scenecut=0"),
];
const X265: &[(&str, &str)] = &[
    ("preset", "ultrafast"),
    ("tune", "zerolatency"),
    ("forced-idr", "1"),
    (
        "x265-params",
        "open-gop=0:scenecut=0:repeat-headers=1:log-level=none",
    ),
];

const fn choice(
    name: &'static str,
    codec: Codec,
    feed: Feed,
    options: &'static [(&'static str, &'static str)],
) -> Choice {
    Choice {
        name,
        codec,
        feed,
        options,
        new_rate: NewRate::Restart,
        key_every: NEVER,
    }
}

const fn new_rate(mut choice: Choice, cost: NewRate) -> Choice {
    choice.new_rate = cost;
    choice
}

const fn rarely(mut choice: Choice) -> Choice {
    choice.key_every = RARELY;
    choice
}

fn nvenc(codec: Codec, feed: Feed) -> Choice {
    let name = match codec {
        Codec::H264 => "h264_nvenc",
        Codec::Hevc => "hevc_nvenc",
    };
    // The card could change it for nothing, but FFmpeg asks it for a key frame
    // each time (`reconfig_encoder` in its nvenc.c, up to 9.0 at least).
    new_rate(choice(name, codec, feed, NVENC), NewRate::KeyFrame)
}

fn amf(codec: Codec, feed: Feed) -> Choice {
    let (name, options) = match codec {
        Codec::H264 => ("h264_amf", AMF),
        Codec::Hevc => ("hevc_amf", AMF_HEVC),
    };
    choice(name, codec, feed, options)
}

fn qsv(codec: Codec, feed: Feed) -> Choice {
    let name = match codec {
        Codec::H264 => "h264_qsv",
        Codec::Hevc => "hevc_qsv",
    };
    rarely(new_rate(choice(name, codec, feed, QSV), NewRate::Free))
}

fn vaapi(codec: Codec, options: &'static [(&'static str, &'static str)]) -> Choice {
    let name = match codec {
        Codec::H264 => "h264_vaapi",
        Codec::Hevc => "hevc_vaapi",
    };
    rarely(choice(name, codec, Feed::Vaapi, options))
}

fn hardware(codec: Codec, pixels: &Pixels) -> Vec<Choice> {
    match pixels {
        Pixels::Cpu(_) if cfg!(windows) => vec![
            nvenc(codec, Feed::Nv12),
            amf(codec, Feed::Nv12),
            qsv(codec, Feed::Nv12),
        ],
        Pixels::Cpu(_) => vec![
            vaapi(codec, VAAPI),
            vaapi(codec, VAAPI_LOW_POWER),
            nvenc(codec, Feed::Nv12),
            qsv(codec, Feed::Nv12),
        ],
        // NVENC isn't here. FFmpeg can't map a DMA-BUF to CUDA; the way
        // round, through Vulkan, needs drivers and a build of FFmpeg that
        // agree, and would save one copy. NVIDIA cards get main memory.
        Pixels::DmaBuf(_) => vec![vaapi(codec, VAAPI), vaapi(codec, VAAPI_LOW_POWER)],
        Pixels::Texture(_) => vec![
            nvenc(codec, Feed::D3d11),
            amf(codec, Feed::D3d11),
            qsv(codec, Feed::Qsv),
        ],
    }
}

fn software(codec: Codec) -> Choice {
    match codec {
        Codec::H264 => new_rate(choice("libx264", codec, Feed::Nv12, X264), NewRate::Free),
        Codec::Hevc => choice("libx265", codec, Feed::I420, X265),
    }
}

/// The encoders for such a picture, best first: a graphics card for any of
/// the codecs before a processor for the first of them. On a processor H.264
/// goes first, because HEVC can't keep up there.
pub(crate) fn choices(codecs: &[Codec], pixels: &Pixels, only: Option<&str>) -> Vec<Choice> {
    let mut all: Vec<_> = codecs.iter().flat_map(|&c| hardware(c, pixels)).collect();
    if matches!(pixels, Pixels::Cpu(_)) {
        let wanted = [Codec::H264, Codec::Hevc]
            .into_iter()
            .filter(|c| codecs.contains(c));
        all.extend(wanted.map(software));
    }
    all.retain(|choice| only.is_none_or(|name| choice.name == name));
    all
}

/// Everything there is, for a test of the options.
#[cfg(test)]
pub(crate) fn every_choice() -> Vec<Choice> {
    [Codec::H264, Codec::Hevc]
        .into_iter()
        .flat_map(|codec| {
            [
                nvenc(codec, Feed::Nv12),
                amf(codec, Feed::Nv12),
                qsv(codec, Feed::Nv12),
                vaapi(codec, VAAPI_LOW_POWER),
                software(codec),
            ]
        })
        .collect()
}
