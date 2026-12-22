use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// Makes Windows give this process every place and size in real pixels, on
/// every screen. The app calls it once, first of all, before it has a window.
/// A process whose manifest already says so keeps what it has.
///
/// Without it Windows scales what it tells the process, pictures and clicks
/// no longer meet, and an HDR screen can't be captured.
pub fn use_real_pixels() {
    // SAFETY: takes a constant. It fails only when this was already chosen,
    // which leaves everything as it was.
    _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
