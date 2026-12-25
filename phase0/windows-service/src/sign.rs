//! A sign above everything, and the stop key. For the thread that made it.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DT_CENTER, DT_WORDBREAK, DrawTextW, EndPaint, InvalidateRect,
    PAINTSTRUCT, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, VK_CONTROL,
    VK_ESCAPE, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetSystemMetrics, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXSCREEN, SW_SHOWNOACTIVATE,
    ShowWindow, WM_HOTKEY, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{Result, w};

/// Blue, green, red: one that no sign-in screen has.
pub const COLOUR: [u8; 3] = [140, 20, 200];
const SIZE: (i32, i32) = (620, 110);

thread_local! {
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

pub struct Sign {
    window: HWND,
    pub place: RECT,
    /// Whether Windows took the stop key.
    pub key_taken: Result<()>,
}

unsafe extern "system" fn answer(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if what != WM_PAINT {
        // SAFETY: passes on what Windows gave.
        return unsafe { DefWindowProcW(window, what, w, l) };
    }
    let mut text: Vec<u16> = TEXT.with_borrow(|text| text.encode_utf16().collect());
    let (mut paint, mut room) = (PAINTSTRUCT::default(), RECT::default());
    // SAFETY: the window is this thread's own, and all records are live.
    unsafe {
        let canvas = BeginPaint(window, &raw mut paint);
        let _ = GetClientRect(window, &raw mut room);
        room.top += 14;
        SetBkMode(canvas, TRANSPARENT);
        SetTextColor(canvas, COLORREF(0x00FF_FFFF));
        DrawTextW(canvas, &mut text, &raw mut room, DT_CENTER | DT_WORDBREAK);
        let _ = EndPaint(window, &raw const paint);
    }
    LRESULT(0)
}

impl Sign {
    pub fn show(text: &str) -> Result<Self> {
        TEXT.set(text.to_owned());
        // SAFETY: takes a number.
        let left = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - SIZE.0) / 2;
        let place = RECT {
            left,
            top: 0,
            right: left + SIZE.0,
            bottom: SIZE.1,
        };
        let [blue, green, red] = COLOUR.map(u32::from);
        // SAFETY: the class's names and function live as long as the program.
        // Making a class that is there already fails, which is no harm.
        unsafe {
            let program = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: program,
                hbrBackground: CreateSolidBrush(COLORREF(red | green << 8 | blue << 16)),
                lpszClassName: w!("farhand-trial-sign"),
                ..WNDCLASSW::default()
            };
            RegisterClassW(&raw const class);
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!("farhand trial"),
                WS_POPUP,
                place.left,
                place.top,
                SIZE.0,
                SIZE.1,
                None,
                None,
                Some(program),
                None,
            )?;
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
            let key_taken = RegisterHotKey(Some(window), 1, keys, VK_ESCAPE.0.into());
            Ok(Self {
                window,
                place,
                key_taken,
            })
        }
    }

    pub fn write(&self, text: &str) {
        TEXT.set(text.to_owned());
        // SAFETY: the window is this thread's own.
        let _ = unsafe { InvalidateRect(Some(self.window), None, true) };
    }

    /// Lets the window live for a while. Gives the way in which the stop key
    /// arrived, if it did.
    pub fn live(&self, time: Duration) -> Option<&'static str> {
        let start = Instant::now();
        loop {
            let mut message = MSG::default();
            // SAFETY: the record is live, and the thread asks for its own.
            while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == WM_HOTKEY {
                    return Some("as a hot key");
                }
                // SAFETY: the message was just given.
                unsafe { DispatchMessageW(&raw const message) };
            }
            // Only these four are asked for, and nothing else that is typed.
            let keys = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_ESCAPE];
            if keys.iter().all(|key| {
                // SAFETY: takes a number. A key that is down makes it negative.
                unsafe { GetAsyncKeyState(key.0.into()) < 0 }
            }) {
                return Some("only by asking for its state");
            }
            if start.elapsed() >= time {
                return None;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

impl Drop for Sign {
    fn drop(&mut self) {
        // SAFETY: made by this thread and destroyed once. The key goes too.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
