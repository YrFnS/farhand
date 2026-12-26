//! What the mouse pointer looks like, by comparing it with the ones Windows
//! has names for. Asking takes a few microseconds.

use std::sync::OnceLock;

use farhand_proto::PointerLook;
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSOR_SUPPRESSED, CURSORINFO, CURSORINFO_FLAGS, GetCursorInfo, HCURSOR,
    IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_HELP, IDC_IBEAM, IDC_NO, IDC_SIZEALL,
    IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT, LoadCursorW,
};
use windows::core::PCWSTR;

const NAMED: [(PCWSTR, PointerLook); 13] = [
    (IDC_ARROW, PointerLook::Arrow),
    (IDC_IBEAM, PointerLook::Text),
    (IDC_HAND, PointerLook::Hand),
    (IDC_CROSS, PointerLook::Cross),
    (IDC_SIZEALL, PointerLook::Move),
    (IDC_SIZEWE, PointerLook::LeftRight),
    (IDC_SIZENS, PointerLook::UpDown),
    (IDC_SIZENWSE, PointerLook::Falling),
    (IDC_SIZENESW, PointerLook::Rising),
    (IDC_NO, PointerLook::Forbidden),
    (IDC_WAIT, PointerLook::Wait),
    (IDC_APPSTARTING, PointerLook::Busy),
    (IDC_HELP, PointerLook::Help),
];

/// `None` while another desktop has the pointer, as the lock screen does.
pub fn pointer_look() -> Option<PointerLook> {
    let about = about()?;
    Some(look(about.flags, about.hCursor))
}

/// The pixel under it, among all screens.
pub fn pointer_at() -> Option<(i32, i32)> {
    let at = about()?.ptScreenPos;
    Some((at.x, at.y))
}

fn about() -> Option<CURSORINFO> {
    let mut about = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    // SAFETY: the pointer is to a live record that says its size.
    unsafe { GetCursorInfo(&raw mut about) }.ok()?;
    Some(about)
}

fn look(flags: CURSORINFO_FLAGS, shape: HCURSOR) -> PointerLook {
    // Windows itself holds it back after a touch, until the mouse moves.
    // No program asked for that, so the viewer still wants to see it.
    if flags != CURSOR_SHOWING && flags != CURSOR_SUPPRESSED || shape.is_invalid() {
        return PointerLook::Hidden;
    }
    let known = known().iter().find(|(known, _)| *known == shape.0 as isize);
    known.map_or(PointerLook::Arrow, |(_, look)| *look)
}

/// A person's own scheme changes the pictures and keeps these handles.
fn known() -> &'static [(isize, PointerLook)] {
    static KNOWN: OnceLock<Vec<(isize, PointerLook)>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let load = |(name, look): (PCWSTR, PointerLook)| {
            // SAFETY: the name is one of Windows' own. What it gives is
            // shared and never freed.
            let shape = unsafe { LoadCursorW(None, name) }.ok()?;
            Some((shape.0 as isize, look))
        };
        NAMED.into_iter().filter_map(load).collect()
    })
}

#[cfg(test)]
#[path = "pointer_look_tests.rs"]
mod tests;
