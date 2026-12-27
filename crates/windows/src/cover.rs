//! Black over every screen, which pictures of the screens leave out.
//!
//! Windows keeps a few things above all windows of an ordinary program: the
//! Start menu, the taskbar, notifications and its own menus. The lock screen
//! and an administrator's question are on a desktop of their own. None of them
//! is covered, and neither is the pointer.

use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{Builder, JoinHandle};

use farhand_platform::{Error, OnLight, Result};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, HWND_TOPMOST, LWA_ALPHA, MSG, PostQuitMessage, PostThreadMessageW,
    RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WM_DESTROY, WM_QUIT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::build;
use crate::errors::failed;

/// Windows 10 2004, the first that leaves a window out of pictures. Before,
/// it shows it in them as black.
const FIRST_BUILD: u32 = 19_041;
/// How soon it is back above a window that came to the top after it, and over
/// a screen that was plugged in.
const AGAIN_MS: u32 = 100;

/// The screens are seen again when this is dropped, or when its program ends.
pub struct Cover {
    /// Where the thread hears that it is over.
    id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Cover {
    /// It is there when this returns.
    pub fn open(on_light: OnLight) -> Result<Self> {
        if build::number() < FIRST_BUILD {
            return Err(Error::Unsupported(
                "That PC's Windows is too old for a dark screen. It takes Windows 10 version 2004 \
                 or newer."
                    .into(),
            ));
        }
        let (told, hears) = sync_channel(1);
        let thread = Builder::new()
            .name("farhand-cover".into())
            .spawn(move || run(&told, on_light))
            .map_err(|e| Error::Failed(format!("It can't start: {e}.")))?;
        let started = hears.recv();
        let id = started.unwrap_or_else(|_| Err(Error::Failed("It ended at once.".into())))?;
        Ok(Self {
            id,
            thread: Some(thread),
        })
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        // SAFETY: takes numbers. The thread has had messages since before its
        // number was told, and one that has ended needs none.
        _ = unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

/// How the thread ends when the window does. [`Cover`] says 0.
const CLOSED: i32 = 1;

const NAME: PCWSTR = w!("farhand dark screen");

unsafe extern "system" fn plain(window: HWND, kind: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if kind == WM_DESTROY {
        // The timer goes with the window, so nothing else would wake the
        // thread.
        // SAFETY: takes a number.
        unsafe { PostQuitMessage(CLOSED) };
    }
    // SAFETY: passes on what Windows gave.
    unsafe { DefWindowProcW(window, kind, first, second) }
}

struct Window(HWND);

impl Window {
    fn black() -> Result<Self> {
        let class = WNDCLASSW {
            lpfnWndProc: Some(plain),
            // SAFETY: takes a number. Nobody has to give this brush back.
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            lpszClassName: NAME,
            ..WNDCLASSW::default()
        };
        // SAFETY: the class and its name live on, and `plain` has the type of
        // a window's function. A second registration fails and does no harm.
        unsafe { RegisterClassW(&raw const class) };
        // It never takes a click or the keyboard.
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: the names are constants, and the rest is numbers.
        let window = unsafe {
            CreateWindowExW(
                style, NAME, NAME, WS_POPUP, 0, 0, 0, 0, None, None, None, None,
            )
        }
        .map_err(|e| failed("there is no window to cover the screens with", &e))?;
        let window = Self(window);
        // Before it is shown: it must never be in a picture, not even once.
        // SAFETY: the window is this thread's own.
        unsafe { SetWindowDisplayAffinity(window.0, WDA_EXCLUDEFROMCAPTURE) }
            .map_err(|e| failed("Windows doesn't leave the cover out of pictures", &e))?;
        // SAFETY: as above.
        unsafe { SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA) }
            .map_err(|e| failed("the cover can't be made black", &e))?;
        window.spread()?;
        Ok(window)
    }

    /// Over all that there is now, and above all windows.
    fn spread(&self) -> Result<()> {
        // SAFETY: takes numbers.
        let [x, y, width, height] = [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|side| unsafe { GetSystemMetrics(side) });
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // SAFETY: the window is this thread's own.
        unsafe { SetWindowPos(self.0, Some(HWND_TOPMOST), x, y, width, height, how) }
            .map_err(|e| failed("the cover can't be shown", &e))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this thread made the window. One that is gone does no harm.
        _ = unsafe { DestroyWindow(self.0) };
    }
}

fn run(told: &SyncSender<Result<u32>>, on_light: OnLight) {
    let window = match Window::black() {
        Ok(window) => window,
        Err(why) => {
            _ = told.send(Err(why));
            return;
        }
    };
    // SAFETY: takes nothing.
    _ = told.send(Ok(unsafe { GetCurrentThreadId() }));
    if let Err(why) = keep(&window) {
        on_light(why);
    }
}

/// Until it isn't wanted any more, which is no error.
fn keep(window: &Window) -> Result<()> {
    // SAFETY: the window is this thread's own, and the timer goes with it.
    if unsafe { SetTimer(Some(window.0), 1, AGAIN_MS, None) } == 0 {
        return Err(Error::Failed("Windows has no timer left.".into()));
    }
    let mut message = MSG::default();
    // SAFETY: the pointer is to a live record. No window is named, so that
    // the word to end arrives, which is for the thread.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: the message is what Windows just gave.
        unsafe { DispatchMessageW(&raw const message) };
        // It fails for a moment while Windows shows its lock screen.
        _ = window.spread();
    }
    if message.wParam == WPARAM(CLOSED as usize) {
        return Err(Error::Lost("Another program closed the cover.".into()));
    }
    Ok(())
}
