//! Running as administrator, for whoever wants to control programs that do:
//! Windows keeps a hand off a program that has more rights than the hand.
//!
//! Windows asks the person each time. No task or service gets around that
//! question: any other program of the account could use it as well.

use windows::Win32::Foundation::HWND;
use windows::Win32::Security::{
    TOKEN_ELEVATION_TYPE, TokenElevationType, TokenElevationTypeFull, TokenElevationTypeLimited,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::owner;
use crate::cli::INSTEAD;
use crate::lang::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It has an administrator's rights.
    Is,
    /// Of an administrator's account, but without the rights so far.
    CanBe,
    /// Another account's password would be needed, and farhand would then run
    /// as that one, with other devices. Or Windows makes no difference here.
    Neither,
}

pub fn standing() -> Standing {
    let kind = owner::ask(TokenElevationType).map(|space| TOKEN_ELEVATION_TYPE(space[0] as i32));
    match kind {
        Some(kind) if kind == TokenElevationTypeFull => Standing::Is,
        Some(kind) if kind == TokenElevationTypeLimited => Standing::CanBe,
        Some(_) | None => Standing::Neither,
    }
}

/// Starts a farhand with an administrator's rights, which takes the place of
/// this one. It waits until the person has answered Windows' question.
pub fn become_one(background: bool) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("farhand can't tell where it is: {error}"))?;
    let words = if background {
        format!("{INSTEAD} --background")
    } else {
        INSTEAD.to_owned()
    };
    // SAFETY: all texts end properly and live until the call is over.
    let answer = unsafe {
        ShellExecuteW(
            Some(HWND::default()),
            w!("runas"),
            &HSTRING::from(program.as_path()),
            &HSTRING::from(words),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Not a handle but a number, and above 32 it went well.
    match answer.0 as usize {
        33.. => Ok(()),
        5 => Err(tr!("Windows asked, and nobody said yes")),
        other => Err(tr!(
            "Windows didn't start it, error {number}",
            number = other
        )),
    }
}
