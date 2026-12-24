//! Linux: pictures on AMD and Intel cards through VAAPI. A captured buffer
//! never leaves the card: it is mapped, scaled and turned into NV12 there.

use std::ffi::{CStr, CString};
use std::os::raw::c_int;
use std::os::unix::ffi::OsStrExt;
use std::ptr::NonNull;

use farhand_platform::{DmaBuf, Error, Frame, Pixels, Result};
use ffmpeg_sys_next as ff;

use crate::convert::Memory;
use crate::drm;
use crate::ff::{AvFrame, BufferRef, check, non_null, set_option};
use crate::filters::{Filters, filters};
use crate::hardware::{self, Kind};

/// The last picture, the next one and what the encoder still holds, twice.
const PICTURES: c_int = 6;

/// `/dev/dri/renderD128` and the ones after it.
pub(crate) fn cards() -> Vec<CString> {
    let Ok(entries) = std::fs::read_dir("/dev/dri") else {
        return Vec::new();
    };
    let mut cards: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().as_bytes().starts_with(b"renderD"))
        .filter_map(|entry| CString::new(entry.path().as_os_str().as_bytes()).ok())
        .collect();
    cards.sort();
    cards
}

/// Main memory to a VAAPI surface.
pub(crate) struct Upload {
    memory: Memory,
    frames: BufferRef,
}

impl Upload {
    pub fn new(card: &CString, frame: &Frame, size: (u32, u32)) -> Result<Self> {
        let device = hardware::device(ff::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI, Some(card))?;
        let kind = Kind {
            format: ff::AVPixelFormat::AV_PIX_FMT_VAAPI,
            content: ff::AVPixelFormat::AV_PIX_FMT_NV12,
            width: size.0,
            height: size.1,
            count: PICTURES,
        };
        Ok(Self {
            memory: Memory::new(frame, kind.content, size)?,
            frames: hardware::frames(&device, &kind, |_| ())?,
        })
    }

    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        let picture = self.memory.convert(frame)?;
        let surface = hardware::frame(&self.frames)?;
        hardware::copy(&picture, &surface)?;
        Ok(surface)
    }

    pub fn frames(&self) -> &BufferRef {
        &self.frames
    }
}

/// A DMA-BUF to a VAAPI surface: `hwmap`, then `scale_vaapi`.
pub(crate) struct Import {
    /// Holds the two filters below.
    graph: Graph,
    source: NonNull<ff::AVFilterContext>,
    sink: NonNull<ff::AVFilterContext>,
    captured: BufferRef,
    frames: BufferRef,
}

struct Graph {
    filters: &'static Filters,
    raw: NonNull<ff::AVFilterGraph>,
}

impl Drop for Graph {
    fn drop(&mut self) {
        let mut graph = self.raw.as_ptr();
        // SAFETY: owned by this wrapper and freed once.
        unsafe { (self.filters.avfilter_graph_free)(&mut graph) };
    }
}

impl Import {
    pub fn new(
        card: &CString,
        frame: &Frame,
        buffer: &DmaBuf,
        (width, height): (u32, u32),
    ) -> Result<Self> {
        let device = hardware::device(ff::AVHWDeviceType::AV_HWDEVICE_TYPE_DRM, Some(card))?;
        let kind = Kind {
            format: ff::AVPixelFormat::AV_PIX_FMT_DRM_PRIME,
            content: drm::content(buffer.fourcc)?,
            width: frame.width,
            height: frame.height,
            count: 0,
        };
        let captured = hardware::frames(&device, &kind, |_| ())?;
        let filters = filters()?;
        // SAFETY: allocates an empty graph.
        let raw = unsafe { (filters.avfilter_graph_alloc)() };
        let raw = non_null(raw, "make a filter graph")?;
        let graph = Graph { filters, raw };
        let source = source(&graph, &kind, &captured)?;
        // hwmap opens VAAPI on the card that the captured frames are on.
        let map = filter(&graph, c"hwmap", "derive_device=vaapi:mode=read")?;
        let scale = filter(
            &graph,
            c"scale_vaapi",
            &format!("w={width}:h={height}:format=nv12:out_color_matrix=bt709:out_range=tv"),
        )?;
        let sink = filter(&graph, c"buffersink", "")?;
        for (from, to) in [(source, map), (map, scale), (scale, sink)] {
            // SAFETY: both filters are in the graph and have one pad each way.
            let code = unsafe { (filters.avfilter_link)(from.as_ptr(), 0, to.as_ptr(), 0) };
            check(code, "join the filters")?;
        }
        // SAFETY: the graph is complete. After it is configured the sink has
        // a pool of its own, which gets a reference of ours here.
        let frames = unsafe {
            check(
                (filters.avfilter_graph_config)(graph.raw.as_ptr(), std::ptr::null_mut()),
                "import the screen's picture on the graphics card",
            )?;
            let pool = (filters.av_buffersink_get_hw_frames_ctx)(sink.as_ptr());
            let pool = non_null(pool, "find the graphics card's pictures")?;
            BufferRef::own(ff::av_buffer_ref(pool.as_ptr()), "keep the pictures")?
        };
        Ok(Self {
            graph,
            source,
            sink,
            captured,
            frames,
        })
    }

    pub fn convert(&mut self, frame: &Frame) -> Result<AvFrame> {
        let Pixels::DmaBuf(buffer) = &frame.pixels else {
            return Err(Error::Failed(
                "the screen's picture changed its kind".into(),
            ));
        };
        let picture = drm::frame(buffer, frame.width, frame.height, &self.captured)?;
        let surface = AvFrame::new()?;
        let filters = self.graph.filters;
        // SAFETY: source and sink live in the graph, which `self` keeps. The
        // source takes the picture's references over.
        unsafe {
            check(
                (filters.av_buffersrc_add_frame)(self.source.as_ptr(), picture.as_ptr()),
                "import the screen's picture",
            )?;
            check(
                (filters.av_buffersink_get_frame)(self.sink.as_ptr(), surface.as_ptr()),
                "scale the screen's picture",
            )?;
        }
        Ok(surface)
    }

    pub fn frames(&self) -> &BufferRef {
        &self.frames
    }
}

fn find(filters: &Filters, name: &CStr) -> Result<NonNull<ff::AVFilter>> {
    // SAFETY: the name is a string.
    let filter = unsafe { (filters.avfilter_get_by_name)(name.as_ptr()) };
    non_null(
        filter.cast_mut(),
        &format!("find FFmpeg's {} filter", name.to_string_lossy()),
    )
}

fn filter(graph: &Graph, name: &CStr, options: &str) -> Result<NonNull<ff::AVFilterContext>> {
    let doing = format!("set up FFmpeg's {} filter", name.to_string_lossy());
    let options = CString::new(options).map_err(|_| Error::Failed(format!("couldn't {doing}")))?;
    let filters = graph.filters;
    let mut context = std::ptr::null_mut();
    // SAFETY: all pointers are valid and the strings outlive the call. The
    // graph owns the new filter.
    let code = unsafe {
        (filters.avfilter_graph_create_filter)(
            &mut context,
            find(filters, name)?.as_ptr(),
            name.as_ptr(),
            options.as_ptr(),
            std::ptr::null_mut(),
            graph.raw.as_ptr(),
        )
    };
    check(code, &doing)?;
    non_null(context, &doing)
}

/// The way into the graph. It must know the card's frames before it starts,
/// so it can't be made in one step as the others are.
fn source(graph: &Graph, kind: &Kind, frames: &BufferRef) -> Result<NonNull<ff::AVFilterContext>> {
    const DOING: &str = "set up FFmpeg's buffer filter";
    let filters = graph.filters;
    // SAFETY: the graph owns the filter. The parameters are ours, get valid
    // values, are only read by the call that takes them, and are freed after
    // it. `priv_` of this filter starts with its `AVClass`.
    unsafe {
        let source = (filters.avfilter_graph_alloc_filter)(
            graph.raw.as_ptr(),
            find(filters, c"buffer")?.as_ptr(),
            c"buffer".as_ptr(),
        );
        let source = non_null(source, DOING)?;
        let parameters = non_null((filters.av_buffersrc_parameters_alloc)(), DOING)?;
        let raw = parameters.as_ptr();
        (*raw).format = kind.format as c_int;
        (*raw).width = kind.width as c_int;
        (*raw).height = kind.height as c_int;
        (*raw).time_base = ff::AVRational { num: 1, den: 60 };
        // The call makes a reference of its own.
        (*raw).hw_frames_ctx = frames.as_ptr();
        let code = (filters.av_buffersrc_parameters_set)(source.as_ptr(), raw);
        ff::av_free(raw.cast());
        check(code, DOING)?;
        // From FFmpeg 7 on the filter wants to know this beforehand. Before,
        // it has no such options and reads it from each frame.
        set_option((*source.as_ptr()).priv_, "colorspace", "gbr");
        set_option((*source.as_ptr()).priv_, "range", "pc");
        check(
            (filters.avfilter_init_str)(source.as_ptr(), std::ptr::null()),
            DOING,
        )?;
        Ok(source)
    }
}
