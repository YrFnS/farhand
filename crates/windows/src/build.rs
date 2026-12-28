//! Which Windows this is.

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// The number that goes up with each version. 0 if Windows keeps it to itself.
pub fn number() -> u32 {
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..OSVERSIONINFOW::default()
    };
    // SAFETY: the pointer is to a live record that says its size.
    let read = unsafe { RtlGetVersion(&raw mut version) };
    if read.is_ok() {
        version.dwBuildNumber
    } else {
        0
    }
}
