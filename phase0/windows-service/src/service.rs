//! The service, in session 0. It starts the helper where the PC's own screen
//! is, times the network, and tries the encoders once.

use std::ffi::c_void;
use std::fs::File;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{ERROR_CALL_NOT_IMPLEMENTED, NO_ERROR};
use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP,
    SERVICE_CONTROL_INTERROGATE, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING,
    SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STATUS_HANDLE, SERVICE_STOP_PENDING,
    SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS, SetServiceStatus,
    StartServiceCtrlDispatcherW,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::core::{PWSTR, Result, w};

use crate::launch::{self, Child};
use crate::network;
use crate::report::{folder, say};

static STOP: AtomicBool = AtomicBool::new(false);
static STATUS: OnceLock<usize> = OnceLock::new();

/// A loop that took this long didn't run: the PC slept or was off.
const GAP: Duration = Duration::from_secs(15);
const NO_SESSION: u32 = u32::MAX;
/// A helper that keeps failing isn't started for ever. While Windows starts
/// the session may be there before its desktop is, so the tries are spread out.
const STARTS: u32 = 15;
const BETWEEN: Duration = Duration::from_secs(4);
const RUNS: &str = "service: runs";
const STOPPED: &str = "stopped as it should be";

pub fn stopping() -> bool {
    STOP.load(Ordering::Relaxed)
}

pub fn up() -> String {
    // SAFETY: takes nothing.
    format!("{:.1} s", unsafe { GetTickCount64() } as f64 / 1000.0)
}

pub fn run() -> Result<()> {
    let mut name: Vec<u16> = "farhand-trial\0".encode_utf16().collect();
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(name.as_mut_ptr()),
            lpServiceProc: Some(begin),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: the table ends with an empty entry, and it and the name live
    // until the call returns, which is when the service has stopped.
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }
}

fn tell(state: SERVICE_STATUS_CURRENT_STATE) {
    let Some(handle) = STATUS.get() else { return };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
        dwWaitHint: 5000,
        ..SERVICE_STATUS::default()
    };
    // SAFETY: the handle came from Windows and is never closed.
    let _ = unsafe {
        SetServiceStatus(
            SERVICE_STATUS_HANDLE(*handle as *mut c_void),
            &raw const status,
        )
    };
}

unsafe extern "system" fn control(what: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match what {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            if !STOP.swap(true, Ordering::Relaxed) {
                say(STOPPED);
            }
            tell(SERVICE_STOP_PENDING);
            NO_ERROR.0
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
        _ => ERROR_CALL_NOT_IMPLEMENTED.0,
    }
}

unsafe extern "system" fn begin(_: u32, _: *mut PWSTR) {
    // SAFETY: the name is a constant and the handler is a plain function.
    let handle = unsafe { RegisterServiceCtrlHandlerExW(w!("farhand-trial"), Some(control), None) };
    let Ok(handle) = handle else { return };
    let _ = STATUS.set(handle.0 as usize);
    tell(SERVICE_RUNNING);
    if let Err(why) = work() {
        say(&format!("service: it can't go on: {why}"));
    }
    tell(SERVICE_STOPPED);
}

fn work() -> Result<()> {
    let before = std::fs::read_to_string(folder().join("report.txt")).unwrap_or_default();
    say("");
    if broke_off(&before) {
        say("service: last time it ended all of a sudden, as when the plug is pulled");
    }
    say(&format!("{RUNS}, {} after Windows started", up()));
    std::thread::spawn(network::watch);

    launch::may_start_others()?;
    let mut media = Media::start();
    let mut helper: Option<(u32, Child)> = None;
    let (mut session, mut starts) = (NO_SESSION, 0);
    let mut tried: Option<Instant> = None;
    let mut last = SystemTime::now();
    while !stopping() {
        let gap = last.elapsed().unwrap_or_default();
        last = SystemTime::now();
        if gap > GAP {
            say(&format!(
                "service: the PC slept or was off for {} s",
                gap.as_secs()
            ));
            std::thread::spawn(network::watch);
        }
        // SAFETY: takes nothing.
        let now = unsafe { WTSGetActiveConsoleSessionId() };
        if now != session {
            say(&format!(
                "service: the PC's own screen shows session {now}, {} after Windows started",
                up()
            ));
            (session, starts, tried) = (now, 0, None);
        }
        let there = helper
            .as_ref()
            .is_some_and(|(of, child)| *of == session && child.runs());
        if !there {
            if let Some((_, old)) = helper.take() {
                if old.runs() {
                    old.end();
                } else {
                    say(&format!("service: the helper ended with {}", old.code()));
                }
            }
            let due = tried.is_none_or(|tried| tried.elapsed() > BETWEEN);
            if session != NO_SESSION && starts < STARTS && due {
                (starts, tried) = (starts + 1, Some(Instant::now()));
                match launch::helper(session) {
                    Ok(child) => helper = Some((session, child)),
                    Err(why) => say(&format!("service: the helper doesn't start: {why}")),
                }
            }
        }
        media.look();
        sleep(Duration::from_millis(500));
    }
    Ok(())
}

/// Whether the run before this one ended without having been told to. What came
/// after that word doesn't count: the helper lives on for a moment.
fn broke_off(report: &str) -> bool {
    report
        .rsplit_once(RUNS)
        .is_some_and(|(_, run)| !run.contains(STOPPED))
}

/// The encoders are tried once, not at each start.
struct Media(Option<(Child, Instant)>);

impl Media {
    fn start() -> Self {
        let output = folder().join("encoders.txt");
        if output.exists() {
            return Self(None);
        }
        let started = File::create(&output)
            .map_err(windows::core::Error::from)
            .and_then(|file| launch::encoders(&folder().join("check_media.exe"), &file));
        match started {
            Ok(child) => {
                say("encoders: trying them as LocalService in session 0");
                Self(Some((child, Instant::now())))
            }
            Err(why) => {
                say(&format!("encoders: their check doesn't start: {why}"));
                Self(None)
            }
        }
    }

    fn look(&mut self) {
        let Some((child, since)) = &self.0 else {
            return;
        };
        if !child.runs() {
            say(&format!(
                "encoders: done with {}, see encoders.txt",
                child.code()
            ));
        } else if since.elapsed() > Duration::from_secs(600) {
            child.end();
            say("encoders: ended after 10 minutes, see encoders.txt for how far they came");
        } else {
            return;
        }
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_after_the_stop_is_no_pulled_plug() {
        let stopped = format!("1  {RUNS}, 9 s\r\n2  {STOPPED}\r\n");
        assert!(!broke_off(""));
        assert!(!broke_off(&stopped));
        assert!(!broke_off(&format!("{stopped}3  helper: desktop\r\n")));
        assert!(broke_off(&format!(
            "{stopped}3  {RUNS}, 8 s\r\n4  helper\r\n"
        )));
    }
}
