//! Windows drops input meant for a program that runs as administrator while
//! farhand doesn't, and says nothing. Its lock screen and admin prompts take
//! no input at all. This finds out, so that people aren't left guessing.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_INFORMATION_CLASS,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel, TokenUIAccess,
};
use windows::Win32::System::StationsAndDesktops::{
    DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint,
};
use windows::core::Owned;

/// Time between two complaints about the same thing.
const REPEAT: Duration = Duration::from_secs(5);

pub struct Blocked {
    /// This process may send input to anyone, or Windows won't say.
    exempt: bool,
    our_level: u32,
    /// The window in front at the last look, and whether it is out of reach.
    front: (HWND, bool),
    /// The same of the last window that something was done to by place.
    under: (HWND, bool),
    told: Option<Instant>,
}

impl Blocked {
    pub fn new() -> Self {
        // SAFETY: takes nothing. The handle it gives always works and needs
        // no closing.
        let token = token(unsafe { GetCurrentProcess() });
        let level = token.as_ref().and_then(level);
        Self {
            exempt: level.is_none() || token.as_ref().is_some_and(ui_access),
            our_level: level.unwrap_or(0),
            front: (HWND::default(), false),
            under: (HWND::default(), false),
            told: None,
        }
    }

    /// An error when keys that were just sent can't have arrived.
    pub fn check(&mut self) -> Result<()> {
        // SAFETY: takes nothing. It may give null, between two windows or
        // while Windows shows a desktop of its own.
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() {
            return if on_a_secure_desktop() {
                Err(secure())
            } else {
                Ok(())
            };
        }
        if front != self.front.0 {
            self.front = (front, !self.exempt && self.is_above_us(front));
        }
        if self.front.1 {
            return Err(Error::NotAllowed(
                "the window in front runs as administrator, and Windows keeps others from \
                 controlling it. Click another window there, or let farhand run as \
                 administrator in its settings there"
                    .into(),
            ));
        }
        Ok(())
    }

    /// An error when a click or a turn of the wheel at this place won't
    /// arrive. They go to the window there, whichever has the keyboard. Ask
    /// before: a click can close the window that it hits.
    pub fn check_at(&mut self, (x, y): (i32, i32)) -> Result<()> {
        // SAFETY: takes a place. It gives null where there is no window.
        let window = unsafe { WindowFromPoint(POINT { x, y }) };
        if window.is_invalid() {
            return if on_a_secure_desktop() {
                Err(secure())
            } else {
                Ok(())
            };
        }
        if window != self.under.0 {
            self.under = (window, !self.exempt && self.is_above_us(window));
        }
        if self.under.1 {
            return Err(Error::NotAllowed(
                "the window there runs as administrator, and Windows keeps others from \
                 controlling it. Close it at that PC, or let farhand run as \
                 administrator in its settings there"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Lets a complaint through once in a while. Each finger movement on a
    /// blocked screen would bring another.
    pub fn seldom(&mut self, result: Result<()>) -> Result<()> {
        if result.is_ok() {
            return result;
        }
        if self.told.is_some_and(|told| told.elapsed() < REPEAT) {
            return Ok(());
        }
        self.told = Some(Instant::now());
        result
    }

    fn is_above_us(&self, window: HWND) -> bool {
        let mut process = 0;
        // SAFETY: the pointer is to a live number. A window that is gone by
        // now makes the call return 0 and leaves the number alone.
        unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
        if process == 0 {
            return false;
        }
        // SAFETY: takes numbers. The handle is closed by `Owned`.
        let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) };
        let Ok(opened) = opened else {
            // Not a process of this person's, or a protected one.
            return true;
        };
        // SAFETY: the handle was just opened and has no other owner.
        let opened = unsafe { Owned::new(opened) };
        // Windows may refuse to show the rights of a program above us, which
        // is an answer too.
        let level = token(*opened).as_ref().and_then(level);
        level.is_none_or(|level| level > self.our_level)
    }
}

/// Why `SendInput` took nothing.
pub fn refused() -> Error {
    if on_a_secure_desktop() {
        secure()
    } else {
        Error::Failed("Windows took no input. Another program may be blocking it".into())
    }
}

fn secure() -> Error {
    Error::NotAllowed(
        "that PC shows its lock screen or asks for an administrator's yes, which farhand can't \
         answer from here"
            .into(),
    )
}

/// Whether the keyboard and the mouse now belong to a desktop that Windows
/// keeps programs out of.
pub fn on_a_secure_desktop() -> bool {
    // SAFETY: takes numbers, and the handle is closed by `Owned`, its only
    // owner.
    let desktop = unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) }
        // SAFETY: as above.
        .map(|desktop| unsafe { Owned::new(desktop) });
    desktop.is_err()
}

fn token(process: HANDLE) -> Option<Owned<HANDLE>> {
    let mut token = HANDLE::default();
    // SAFETY: the pointer is to a live handle, which the call fills.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: the call succeeded, so the handle is good, and it has no other
    // owner.
    Some(unsafe { Owned::new(token) })
}

/// How far up a program is: 0x2000 for an ordinary one, 0x3000 for one that
/// runs as administrator.
fn level(token: &Owned<HANDLE>) -> Option<u32> {
    // A label is a pointer and a number, and the id it points to follows it.
    // Such ids take 12 bytes. In u64s, so that the pointer is aligned.
    let mut space = [0_u64; 16];
    ask(token, TokenIntegrityLevel, &mut space)?;
    // SAFETY: the call filled the start of `space` with a label, `space` is
    // large and aligned enough for one, and lives on below.
    let label = unsafe { &*space.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
    // SAFETY: the label's id was written by Windows into `space`, and its
    // last part is the level. Both calls give pointers into it.
    unsafe {
        let parts = *GetSidSubAuthorityCount(label.Label.Sid);
        let last = u32::from(parts).checked_sub(1)?;
        Some(*GetSidSubAuthority(label.Label.Sid, last))
    }
}

/// Signed programs in the Windows and Program Files folders can ask for the
/// right to control everything.
fn ui_access(token: &Owned<HANDLE>) -> bool {
    let mut answer = [0_u64; 1];
    // The answer fills the first half.
    ask(token, TokenUIAccess, &mut answer).is_some() && answer[0] as u32 != 0
}

fn ask(token: &Owned<HANDLE>, what: TOKEN_INFORMATION_CLASS, space: &mut [u64]) -> Option<()> {
    let size = size_of_val(space) as u32;
    let mut used = 0;
    // SAFETY: the pointer and the size are those of `space`, so the call
    // writes inside it or fails.
    let asked = unsafe {
        let space = space.as_mut_ptr().cast::<c_void>();
        GetTokenInformation(**token, what, Some(space), size, &raw mut used)
    };
    asked.ok()
}

#[cfg(test)]
#[path = "blocked_tests.rs"]
mod tests;
