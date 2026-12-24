//! FFmpeg's filter library, which only a picture on an AMD or Intel card
//! needs. It brings a dozen others along, and some 18 MB of memory, so it is
//! loaded with the first such picture and not with the program.

use std::sync::OnceLock;

use farhand_platform::{Error, Result};
use ffmpeg_sys_next as ff;
use libloading::Library;

/// The one that these headers describe, by the name every distribution uses.
fn name() -> String {
    format!("libavfilter.so.{}", ff::LIBAVFILTER_VERSION_MAJOR)
}

/// Functions with the names and types of the headers.
macro_rules! functions {
    ($($name:ident: fn($($argument:ty),*) $(-> $answer:ty)?;)*) => {
        pub(crate) struct Filters {
            $(pub $name: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
            _library: Library,
        }

        impl Filters {
            fn load() -> std::result::Result<Self, libloading::Error> {
                // SAFETY: FFmpeg's library does nothing when it is loaded.
                // Each function is taken by the type that the headers of the
                // same major version give it, which the lines in `headers`
                // compare, and the library stays as long as they do.
                unsafe {
                    let library = Library::new(name())?;
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        _library: library,
                    })
                }
            }
        }

        /// Never called. It doesn't compile when a type above is wrong.
        #[allow(dead_code)]
        fn headers() {
            $(let _: unsafe extern "C" fn($($argument),*) $(-> $answer)? = ff::$name;)*
        }
    };
}

functions! {
    avfilter_get_by_name: fn(*const std::ffi::c_char) -> *const ff::AVFilter;
    avfilter_graph_alloc: fn() -> *mut ff::AVFilterGraph;
    avfilter_graph_alloc_filter: fn(
        *mut ff::AVFilterGraph,
        *const ff::AVFilter,
        *const std::ffi::c_char
    ) -> *mut ff::AVFilterContext;
    avfilter_graph_create_filter: fn(
        *mut *mut ff::AVFilterContext,
        *const ff::AVFilter,
        *const std::ffi::c_char,
        *const std::ffi::c_char,
        *mut std::ffi::c_void,
        *mut ff::AVFilterGraph
    ) -> std::ffi::c_int;
    avfilter_graph_config: fn(*mut ff::AVFilterGraph, *mut std::ffi::c_void) -> std::ffi::c_int;
    avfilter_graph_free: fn(*mut *mut ff::AVFilterGraph);
    avfilter_init_str: fn(*mut ff::AVFilterContext, *const std::ffi::c_char) -> std::ffi::c_int;
    avfilter_link: fn(
        *mut ff::AVFilterContext,
        std::ffi::c_uint,
        *mut ff::AVFilterContext,
        std::ffi::c_uint
    ) -> std::ffi::c_int;
    av_buffersink_get_frame: fn(*mut ff::AVFilterContext, *mut ff::AVFrame) -> std::ffi::c_int;
    av_buffersink_get_hw_frames_ctx: fn(*const ff::AVFilterContext) -> *mut ff::AVBufferRef;
    av_buffersrc_add_frame: fn(*mut ff::AVFilterContext, *mut ff::AVFrame) -> std::ffi::c_int;
    av_buffersrc_parameters_alloc: fn() -> *mut ff::AVBufferSrcParameters;
    av_buffersrc_parameters_set: fn(
        *mut ff::AVFilterContext,
        *mut ff::AVBufferSrcParameters
    ) -> std::ffi::c_int;
}

/// The library, once for the whole program.
pub(crate) fn filters() -> Result<&'static Filters> {
    static FILTERS: OnceLock<std::result::Result<Filters, String>> = OnceLock::new();
    let loaded = FILTERS.get_or_init(|| Filters::load().map_err(|e| e.to_string()));
    loaded.as_ref().map_err(|why| {
        Error::Unsupported(format!(
            "FFmpeg's {} is missing or of another version ({why})",
            name()
        ))
    })
}

#[cfg(test)]
#[path = "filters_tests.rs"]
mod tests;
