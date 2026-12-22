//! A phone's own buttons, as the nearest thing Windows has.

use farhand_platform::{Error, Result};
use farhand_proto::{Key, SystemKey};
use windows::Win32::System::Power::{ES_DISPLAY_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, VK_BROWSER_BACK, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};

use super::post;
use crate::errors::failed;
use crate::keys::{Stroke, stroke};

pub fn press(key: SystemKey) -> Result<()> {
    let taps = match key {
        SystemKey::Back => media(VK_BROWSER_BACK.0, 0x6A),
        // The desktop is a PC's home screen.
        SystemKey::Home => with_windows_key(Key::D),
        SystemKey::Recents => with_windows_key(Key::TAB),
        // On Windows 10 both are one panel, and there Win+N does nothing.
        SystemKey::Notifications if has_a_panel_for_notifications() => with_windows_key(Key::N),
        SystemKey::Notifications | SystemKey::QuickSettings => with_windows_key(Key::A),
        SystemKey::VolumeUp => media(VK_VOLUME_UP.0, 0x30),
        SystemKey::VolumeDown => media(VK_VOLUME_DOWN.0, 0x2E),
        SystemKey::Mute => media(VK_VOLUME_MUTE.0, 0x20),
        SystemKey::Wake => {
            // SAFETY: takes a flag. Without the one that makes it last, it
            // only starts the screen's idle time over.
            unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED) };
            // A screen that is off already comes on for a hand on the mouse.
            touch_the_mouse()
        }
        SystemKey::Lock => {
            // SAFETY: takes nothing.
            return unsafe { LockWorkStation() }.map_err(|e| failed("the PC did not lock", &e));
        }
        SystemKey::Power => {
            return Err(Error::Unsupported(
                "a PC has no such button to press from here. Lock it instead".into(),
            ));
        }
        SystemKey::SecureAttention => {
            return Err(Error::Unsupported(
                "Windows takes Ctrl+Alt+Del only from farhand's service, which that PC doesn't \
                 have yet"
                    .into(),
            ));
        }
    };
    post::post(&taps)
}

/// Wakes a sleeping screen. On the lock screen it can't, and needn't.
pub fn nudge() {
    _ = post::post(&touch_the_mouse());
}

fn touch_the_mouse() -> Vec<INPUT> {
    vec![post::move_by(1, 0), post::move_by(-1, 0)]
}

fn with_windows_key(key: Key) -> Vec<INPUT> {
    let strokes = [stroke(Key::META_LEFT), stroke(key)];
    let [Some(windows), Some(key)] = strokes else {
        return Vec::new();
    };
    vec![
        post::key(windows, true),
        post::key(key, true),
        post::key(key, false),
        post::key(windows, false),
    ]
}

/// Keys that go by their code, since not every keyboard layout has them.
fn media(code: u16, scan: u16) -> Vec<INPUT> {
    let stroke = Stroke {
        scan,
        extended: true,
        code,
    };
    vec![post::key(stroke, true), post::key(stroke, false)]
}

/// Whether this is Windows 11.
fn has_a_panel_for_notifications() -> bool {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..OSVERSIONINFOW::default()
    };
    // SAFETY: the pointer is to a live record that says its size.
    let read = unsafe { RtlGetVersion(&raw mut version) };
    read.is_ok() && version.dwBuildNumber >= 22_000
}
