//! Windows: ffmpeg captures the screen itself; clicks go through `SendInput`.

use std::io;
use std::process::ChildStdin;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SetProcessDPIAware,
};

use crate::{Options, Result};

fn grab(options: &Options) -> Vec<String> {
    let screen = options.screen.as_deref().unwrap_or("0");
    let source = format!("ddagrab=output_idx={screen}:framerate={}", options.fps);
    ["-f", "lavfi", "-i", &source].map(String::from).to_vec()
}

pub fn probe_input(options: &Options, _: (u32, u32)) -> Vec<String> {
    grab(options)
}

pub fn live_input(options: &Options, _: (u32, u32)) -> Vec<String> {
    grab(options)
}

pub fn screen_size(_: &Options) -> Result<(u32, u32)> {
    // SAFETY: neither call takes a pointer.
    let (width, height) = unsafe {
        SetProcessDPIAware();
        (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    if width <= 0 || height <= 0 {
        return Err("Windows gives no screen size".into());
    }
    Ok((width as u32, height as u32))
}

/// Nothing to feed. ffmpeg's input stays open until the session ends it.
pub fn feed(_: &Options, _: (u32, u32), _: ChildStdin) -> Result<()> {
    Ok(())
}

pub struct Mouse;

impl Mouse {
    pub fn open(_: &Options) -> Result<Self> {
        Ok(Self)
    }

    /// A left click in the middle of the first screen.
    pub fn click(&mut self) -> Result<()> {
        // 0 to 65535 is the whole first screen, whatever its size.
        let middle = |flags: MOUSE_EVENT_FLAGS| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 32768,
                    dy: 32768,
                    mouseData: 0,
                    dwFlags: flags | MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let events = [middle(MOUSEEVENTF_LEFTDOWN), middle(MOUSEEVENTF_LEFTUP)];
        // SAFETY: the pointer and the count are those of `events`, and the
        // size is that of one event.
        let taken = unsafe {
            SendInput(
                events.len() as u32,
                events.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        if taken as usize == events.len() {
            Ok(())
        } else {
            Err(format!("Windows refused the click: {}", io::Error::last_os_error()).into())
        }
    }
}
