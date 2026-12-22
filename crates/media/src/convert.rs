//! From a captured picture to what one encoder takes: its format, its size
//! and its kind of memory.

use std::ffi::CString;

use farhand_platform::{CpuPixels, Error, Frame, Pixels, Result};
use ffmpeg_sys_next::AVPixelFormat;

use crate::choice::Feed;
use crate::ff::{AvFrame, BufferRef};
use crate::pool::PicturePool;
use crate::rgb;
use crate::scale::{Colours, Scaler, Side, lend, side_of};
#[cfg(target_os = "linux")]
use crate::vaapi;
#[cfg(windows)]
use crate::{d3d11, qsv};

/// Main memory to main memory, in up to two steps: `rgb` changes the colours,
/// FFmpeg's scaler the size. Together they take half as long as the scaler
/// alone.
pub(crate) struct Memory {
    /// Where the colours are changed when a second step follows.
    between: Option<PicturePool>,
    scaler: Option<Scaler>,
    pool: PicturePool,
}

impl Memory {
    pub fn new(frame: &Frame, format: AVPixelFormat, (width, height): (u32, u32)) -> Result<Self> {
        let mut from = side_of(cpu(frame)?, frame.width, frame.height);
        let to = Side {
            format,
            width,
            height,
            colours: Colours::VIDEO,
        };
        let even = from.width.is_multiple_of(2) && from.height.is_multiple_of(2);
        let mut between = None;
        if from.colours == Colours::RGB && even {
            from.format = AVPixelFormat::AV_PIX_FMT_NV12;
            from.colours = Colours::VIDEO;
            if from == to {
                return Ok(Self {
                    between: None,
                    scaler: None,
                    pool: PicturePool::new(format, width, height)?,
                });
            }
            between = Some(PicturePool::new(from.format, from.width, from.height)?);
        }
        Ok(Self {
            between,
            scaler: Some(Scaler::new(from, to)?),
            pool: PicturePool::new(format, width, height)?,
        })
    }

    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        let (pixels, width, height) = (cpu(frame)?, frame.width, frame.height);
        let mut to = self.pool.get()?;
        let Some(scaler) = &mut self.scaler else {
            rgb::to_nv12(pixels, width, height, &mut to)?;
            return Ok(to);
        };
        let from = match &self.between {
            Some(pool) => {
                let mut between = pool.get()?;
                rgb::to_nv12(pixels, width, height, &mut between)?;
                between
            }
            None => lend(pixels, width, height)?,
        };
        scaler.run(&from, &mut to)?;
        Ok(to)
    }
}

fn cpu(frame: &Frame) -> Result<&CpuPixels> {
    match &frame.pixels {
        Pixels::Cpu(pixels) => Ok(pixels),
        Pixels::DmaBuf(_) | Pixels::Texture(_) => Err(Error::Unsupported(
            "this encoder needs the picture in main memory".into(),
        )),
    }
}

pub(crate) enum Converter {
    Memory(Memory),
    #[cfg(target_os = "linux")]
    Upload(vaapi::Upload),
    #[cfg(target_os = "linux")]
    Import(vaapi::Import),
    #[cfg(windows)]
    Texture(d3d11::Processor),
    #[cfg(windows)]
    Qsv(qsv::Processor),
}

/// The graphics cards to try for a feed. `None` leaves it to the encoder.
pub(crate) fn cards(feed: Feed) -> Vec<Option<CString>> {
    match feed {
        #[cfg(target_os = "linux")]
        Feed::Vaapi => vaapi::cards().into_iter().map(Some).collect(),
        #[cfg(not(target_os = "linux"))]
        Feed::Vaapi => Vec::new(),
        Feed::Nv12 | Feed::I420 | Feed::D3d11 | Feed::Qsv => vec![None],
    }
}

impl Converter {
    /// For pictures like `frame`, which come out at `size`.
    pub fn open(
        feed: Feed,
        card: Option<&CString>,
        frame: &Frame,
        size: (u32, u32),
    ) -> Result<Self> {
        match (feed, &frame.pixels) {
            (Feed::Nv12, _) => {
                Memory::new(frame, AVPixelFormat::AV_PIX_FMT_NV12, size).map(Self::Memory)
            }
            (Feed::I420, _) => {
                Memory::new(frame, AVPixelFormat::AV_PIX_FMT_YUV420P, size).map(Self::Memory)
            }
            #[cfg(target_os = "linux")]
            (Feed::Vaapi, Pixels::Cpu(_)) => {
                vaapi::Upload::new(required(card)?, frame, size).map(Self::Upload)
            }
            #[cfg(target_os = "linux")]
            (Feed::Vaapi, Pixels::DmaBuf(buffer)) => {
                vaapi::Import::new(required(card)?, frame, buffer, size).map(Self::Import)
            }
            #[cfg(windows)]
            (Feed::D3d11, Pixels::Texture(texture)) => {
                d3d11::Processor::new(frame, texture, size, 0).map(Self::Texture)
            }
            #[cfg(windows)]
            (Feed::Qsv, Pixels::Texture(texture)) => {
                qsv::Processor::new(frame, texture, size).map(Self::Qsv)
            }
            (Feed::Vaapi | Feed::D3d11 | Feed::Qsv, _) => {
                let _ = card;
                Err(Error::Unsupported(
                    "this encoder can't take such a picture".into(),
                ))
            }
        }
    }

    /// The picture as the encoder wants it. Keep `frame` until it is encoded:
    /// a graphics card may still be reading it when this returns.
    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        match self {
            Self::Memory(memory) => memory.convert(frame),
            #[cfg(target_os = "linux")]
            Self::Upload(upload) => upload.convert(frame),
            #[cfg(target_os = "linux")]
            Self::Import(import) => import.convert(frame),
            #[cfg(windows)]
            Self::Texture(processor) => processor.convert(frame),
            #[cfg(windows)]
            Self::Qsv(processor) => processor.convert(frame),
        }
    }

    /// The pool that the frames of `convert` come from, when they are on a
    /// graphics card.
    pub fn frames(&self) -> Option<&BufferRef> {
        match self {
            Self::Memory(_) => None,
            #[cfg(target_os = "linux")]
            Self::Upload(upload) => Some(upload.frames()),
            #[cfg(target_os = "linux")]
            Self::Import(import) => Some(import.frames()),
            #[cfg(windows)]
            Self::Texture(processor) => Some(processor.frames()),
            #[cfg(windows)]
            Self::Qsv(processor) => Some(processor.frames()),
        }
    }
}

#[cfg(target_os = "linux")]
fn required(card: Option<&CString>) -> Result<&CString> {
    card.ok_or_else(|| Error::Unsupported("there is no graphics card".into()))
}
