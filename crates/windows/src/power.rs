//! Sleep, restart and lock, as the Start menu does them.

use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::Result;
use farhand_proto::PowerAct;
use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK, WTSFreeMemory, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::Shutdown::{
    EWX_REBOOT, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

use crate::errors::failed;
use crate::input::on_a_secure_desktop;

/// Sleep returns once the PC is awake again. A restart asks each program to
/// close, and one with unsaved work holds it up on the screen.
pub fn power(act: PowerAct) -> Result<()> {
    may_shut_down().map_err(|e| failed("that PC doesn't let farhand do this", &e))?;
    match act {
        PowerAct::Sleep => {
            // SAFETY: takes flags: sleep and don't hibernate, and wake for
            // whatever wakes it at other times.
            if unsafe { SetSuspendState(0, 0, 0) } != 0 {
                Ok(())
            } else {
                Err(failed("that PC didn't go to sleep", &last()))
            }
        }
        PowerAct::Restart => {
            let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
            // SAFETY: takes flags.
            unsafe { ExitWindowsEx(EWX_REBOOT, reason) }
                .map_err(|e| failed("that PC didn't restart", &e))
        }
    }
}

/// How long the lock screen may take to come up.
const COMES_UP: Duration = Duration::from_secs(3);

/// Locks this PC, and returns once its lock screen is up or doesn't come.
/// Whether it did.
pub fn lock() -> bool {
    // SAFETY: takes nothing. An error, as where a rule forbids it, leaves the
    // PC as it is, which is looked at below.
    let asked = unsafe { LockWorkStation() }.is_ok();
    let end = Instant::now() + COMES_UP;
    // An administrator's question has a desktop that nobody gets at either.
    let is_up = || on_a_secure_desktop() && is_locked() != Some(false);
    while asked && !is_up() && Instant::now() < end {
        sleep(Duration::from_millis(20));
    }
    is_up()
}

/// `None` where Windows doesn't say.
fn is_locked() -> Option<bool> {
    let mut about = PWSTR::null();
    let mut bytes = 0;
    // SAFETY: the pointers are to live places, which the call fills.
    let asked = unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &raw mut about,
            &raw mut bytes,
        )
    };
    asked.ok()?;
    let whole = usize::try_from(bytes).is_ok_and(|bytes| bytes >= size_of::<WTSINFOEXW>());
    let flags = whole.then(|| {
        // SAFETY: the memory is that long, and the first level is the only
        // one there is.
        unsafe {
            let about = about.0.cast::<WTSINFOEXW>().read_unaligned();
            about.Data.WTSInfoExLevel1.SessionFlags
        }
    });
    // SAFETY: the call above gave it, and nobody uses it any more.
    unsafe { WTSFreeMemory(about.0.cast()) };
    match u32::try_from(flags?) {
        Ok(WTS_SESSIONSTATE_LOCK) => Some(true),
        Ok(WTS_SESSIONSTATE_UNLOCK) => Some(false),
        _ => None,
    }
}

fn last() -> windows::core::Error {
    windows::core::Error::from_thread()
}

/// Every person has this privilege, but a program has to switch it on.
fn may_shut_down() -> windows::core::Result<()> {
    let mut token = HANDLE::default();
    let access = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
    // SAFETY: the handle is this process's own, and the pointer is to a live
    // place for the new one, which is closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), access, &raw mut token) }?;
    let done = switch_on(token);
    // SAFETY: it was opened above, and nobody else has it.
    let closed = unsafe { CloseHandle(token) };
    done.and(closed)
}

fn switch_on(token: HANDLE) -> windows::core::Result<()> {
    let mut wanted = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Attributes: SE_PRIVILEGE_ENABLED,
            ..LUID_AND_ATTRIBUTES::default()
        }],
    };
    let [one] = &mut wanted.Privileges;
    // SAFETY: the name is a constant that ends properly, and the pointer is
    // to a live record.
    unsafe { LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &raw mut one.Luid) }?;
    // SAFETY: the record is live and holds the one privilege it says it
    // does. Nothing is asked to be written back.
    unsafe { AdjustTokenPrivileges(token, false, Some(&raw const wanted), 0, None, None) }?;
    // It also succeeds when it did nothing.
    // SAFETY: takes nothing.
    if unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
        return Err(ERROR_NOT_ALL_ASSIGNED.into());
    }
    Ok(())
}

/// Nothing here puts the PC to sleep. What comes before that is tried.
#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
