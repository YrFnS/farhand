//! A window that is opened for someone who controls this PC. Windows lets
//! only the program that is in front put another window there, and for that
//! person farhand isn't in front.

use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, HWND_TOPMOST, IsWindowVisible, SWP_ASYNCWINDOWPOS, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos,
};
use windows::core::BOOL;

const LOOK_EVERY: Duration = Duration::from_millis(50);
/// A slow disk can keep a file dialog this long.
const LOOKS: u32 = 200;

/// Puts the next window of this thread above all others, once it shows.
pub fn bring_next_dialog() {
    // SAFETY: takes nothing.
    let thread = unsafe { GetCurrentThreadId() };
    // Without another thread the window opens all the same.
    _ = std::thread::Builder::new()
        .name("in-front".into())
        .spawn(move || (0..LOOKS).any(|_| bring(thread)));
}

fn bring(thread: u32) -> bool {
    std::thread::sleep(LOOK_EVERY);
    let mut found = HWND::default();
    // SAFETY: the function gets the address of `found`, which lives longer
    // than the call. It returns false when a window ended the search.
    _ = unsafe { EnumThreadWindows(thread, Some(first_shown), LPARAM((&raw mut found) as isize)) };
    if found.is_invalid() {
        return false;
    }
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS;
    // SAFETY: Windows answers with an error for a window that is gone.
    unsafe {
        _ = SetWindowPos(found, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        // It may say no. Then a click does it, as the window can be seen.
        _ = SetForegroundWindow(found);
    }
    true
}

extern "system" fn first_shown(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: Windows hands over a window that is there.
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return true.into();
    }
    // SAFETY: `bring` passes the address of a live handle, on this thread.
    unsafe { *(found.0 as *mut HWND) = window };
    false.into()
}

#[cfg(test)]
#[path = "in_front_windows_tests.rs"]
mod tests;
