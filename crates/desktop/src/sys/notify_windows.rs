//! Messages from farhand while its window is closed, as Windows'
//! notifications. They belong to an icon beside the clock. Slint keeps its
//! own to itself, so this one comes and goes with the message.

use std::time::Duration;

use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_TIP, NIIF_NONE, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, LoadIconW, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

/// Windows takes the message away with its icon.
const STAYS: Duration = Duration::from_secs(10);
/// How the build names farhand's icon inside the program.
const ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(1));

/// Shows it, and returns before it is there.
pub fn show(title: String, text: String) {
    let work = move || _ = tell(&title, &text);
    _ = std::thread::Builder::new()
        .name("notify".into())
        .spawn(work);
}

fn tell(title: &str, text: &str) -> windows::core::Result<()> {
    // SAFETY: the window and the icon are this thread's own, and every text
    // in `data` ends with a zero, as it is all zeros at first and never full.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("farhand"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        )?;
        let mut data = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or_default(),
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_INFO,
            hIcon: LoadIconW(Some(module.into()), ICON).unwrap_or_default(),
            dwInfoFlags: NIIF_NONE,
            ..NOTIFYICONDATAW::default()
        };
        fill(&mut data.szTip, "farhand");
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, text);
        let shown = Shell_NotifyIconW(NIM_ADD, &raw const data).ok();
        if shown.is_ok() {
            std::thread::sleep(STAYS);
            _ = Shell_NotifyIconW(NIM_DELETE, &raw const data);
        }
        DestroyWindow(window)?;
        shown
    }
}

/// As much of the text as there is room for, and the zero after it.
fn fill(room: &mut [u16], text: &str) {
    let mut at = 0;
    for letter in text.chars() {
        let mut pair = [0; 2];
        let letter = letter.encode_utf16(&mut pair);
        if at + letter.len() >= room.len() {
            break;
        }
        room[at..at + letter.len()].copy_from_slice(letter);
        at += letter.len();
    }
}

#[cfg(test)]
#[path = "notify_windows_tests.rs"]
mod tests;
