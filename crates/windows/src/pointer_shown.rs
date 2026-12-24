//! A PC without a mouse shows no pointer, so nobody who looks at it from afar
//! would see where theirs is. Windows shows one all the same while Mouse
//! Keys, a setting for people who can't use a mouse, is on.

use std::sync::{Mutex, PoisonError};

use windows::Win32::UI::Accessibility::MOUSEKEYS;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, MKF_AVAILABLE, MKF_MOUSEKEYSON, SM_MOUSEPRESENT, SPI_GETMOUSEKEYS,
    SPI_SETMOUSEKEYS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::Result;

use crate::loan::Loan;

/// No sound, no sign and no shortcut. The number block still types numbers;
/// only with Num Lock off do its keys move the pointer.
const JUST_ON: u32 = MKF_MOUSEKEYSON | MKF_AVAILABLE;

static MOUSE_KEYS: Mutex<Loan<MOUSEKEYS>> = Mutex::new(Loan::new());

/// The pointer shows until this is dropped.
pub struct PointerShown(());

impl PointerShown {
    /// `None` when there is a mouse, or Windows says no. Nothing is lost then
    /// but the pointer.
    pub fn new() -> Option<Self> {
        // SAFETY: takes a number.
        if unsafe { GetSystemMetrics(SM_MOUSEPRESENT) } != 0 {
            return None;
        }
        Self::with_mouse_keys().ok()
    }

    fn with_mouse_keys() -> Result<Self> {
        let mut loan = MOUSE_KEYS.lock().unwrap_or_else(PoisonError::into_inner);
        loan.take(|| -> Result<_> {
            let before = read()?;
            if before.dwFlags & MKF_MOUSEKEYSON != 0 {
                return Ok(None);
            }
            write(MOUSEKEYS {
                dwFlags: JUST_ON,
                ..before
            })?;
            Ok(Some(before))
        })?;
        Ok(Self(()))
    }
}

impl Drop for PointerShown {
    fn drop(&mut self) {
        let mut loan = MOUSE_KEYS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(before) = loan.give_back() {
            _ = write(before);
        }
    }
}

fn read() -> Result<MOUSEKEYS> {
    let mut keys = MOUSEKEYS {
        cbSize: size_of::<MOUSEKEYS>() as u32,
        ..MOUSEKEYS::default()
    };
    // SAFETY: the pointer is to a live record of the kind that this question
    // fills, and it says its size.
    unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSEKEYS,
            keys.cbSize,
            Some((&raw mut keys).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }?;
    Ok(keys)
}

/// Until the person signs out at most: nothing is saved in their profile.
fn write(mut keys: MOUSEKEYS) -> Result<()> {
    // SAFETY: as above. Windows only reads it.
    unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSEKEYS,
            keys.cbSize,
            Some((&raw mut keys).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
}

#[cfg(test)]
#[path = "pointer_shown_tests.rs"]
mod tests;
