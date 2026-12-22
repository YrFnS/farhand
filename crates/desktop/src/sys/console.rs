//! A released farhand.exe opens no console of its own. Started from one, it
//! still answers there.

use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

pub fn attach() {
    // SAFETY: no conditions. It fails when there is no console to use, and
    // then there is nobody to read either.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
