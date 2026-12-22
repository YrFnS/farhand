//! A window that writes down what reaches it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use farhand_windows::WindowsDesktop;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SetForegroundWindow, TranslateMessage, WM_KEYFIRST,
    WM_KEYLAST, WM_MOUSEFIRST, WM_MOUSELAST, WNDCLASSW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{s, w};

pub const LEFT: i32 = 100;
pub const TOP: i32 = 80;
const WIDTH: i32 = 640;
const HEIGHT: i32 = 480;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message {
    pub kind: u32,
    pub first: usize,
    pub second: isize,
}

/// The tests run one at a time, since they share the keyboard anyway.
static GOT: Mutex<Vec<Message>> = Mutex::new(Vec::new());

fn take() -> Vec<Message> {
    std::mem::take(&mut GOT.lock().unwrap())
}

pub struct Window(HWND);

impl Window {
    pub fn open() -> Self {
        let class = WNDCLASSW {
            lpfnWndProc: Some(note),
            lpszClassName: w!("farhand test"),
            ..WNDCLASSW::default()
        };
        // SAFETY: the class and its name live on, and `note` has the type of
        // a window's function. A second registration fails and does no harm.
        let window = unsafe {
            RegisterClassW(&raw const class);
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("farhand test"),
                w!("farhand test"),
                WS_POPUP | WS_VISIBLE,
                LEFT,
                TOP,
                WIDTH,
                HEIGHT,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let start = Instant::now();
        // SAFETY: the window is this thread's own.
        while unsafe {
            _ = SetForegroundWindow(window);
            GetForegroundWindow()
        } != window
        {
            assert!(start.elapsed() < Duration::from_secs(5), "never in front");
            pump(Duration::from_millis(50));
        }
        pump(Duration::from_millis(200));
        take();
        Self(window)
    }

    /// The keyboard and mouse messages since the last call.
    pub fn got(&self) -> Vec<Message> {
        pump(Duration::from_millis(60));
        take()
    }

    pub fn got_only(&self, kinds: &[u32]) -> Vec<Message> {
        let mut got = self.got();
        got.retain(|message| kinds.contains(&message.kind));
        got
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this thread made the window.
        _ = unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn note(window: HWND, kind: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    let ours = (WM_KEYFIRST..=WM_KEYLAST).contains(&kind)
        || (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&kind);
    if ours {
        GOT.lock().unwrap().push(Message {
            kind,
            first: first.0,
            second: second.0,
        });
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows gave.
    unsafe { DefWindowProcW(window, kind, first, second) }
}

/// Handles this thread's messages until none came for `quiet`.
pub fn pump(quiet: Duration) {
    let mut last = Instant::now();
    let mut message = MSG::default();
    while last.elapsed() < quiet {
        // SAFETY: the pointer is to a live message, which is then used as it
        // was filled.
        unsafe {
            while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
                _ = TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
                last = Instant::now();
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Wine 9 passes a key's number on but doesn't work out the key from it, as
/// Windows does.
pub fn is_wine() -> bool {
    // SAFETY: the names are constants, and ntdll is in every process.
    unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll")).unwrap();
        GetProcAddress(ntdll, s!("wine_get_version")).is_some()
    }
}

pub fn desktop() -> WindowsDesktop {
    farhand_windows::use_real_pixels();
    WindowsDesktop::new(1 << 20).unwrap()
}
