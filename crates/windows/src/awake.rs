//! While someone looks at this PC: its screen stays on, and Windows lets
//! farhand be on time although its windows are hidden.

use std::marker::PhantomData;
use std::time::Duration;

use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

use crate::input::nudge;

/// No setting turns a screen off sooner after the last touch of a key.
const MAY_BE_OFF: Duration = Duration::from_secs(55);
/// In milliseconds, the finest that every Windows gives.
const TICK: u32 = 1;

/// Windows counts the wish for a lit screen by thread, so this can't leave
/// the one that made it.
pub struct Awake {
    exact: bool,
    stays_here: PhantomData<*const ()>,
}

impl Awake {
    pub fn new() -> Self {
        // SAFETY: takes flags. It lasts until `drop`, or the thread's end.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)
        };
        // That keeps a screen on. One that is off comes on only for a hand
        // on the mouse, and until then Windows has no picture of it.
        if idle() > MAY_BE_OFF {
            nudge();
        }
        // The network sends a picture's packets a millisecond or two apart.
        // By itself Windows wakes a program only every 16, which would make
        // each picture that much later on its way through the internet.
        // SAFETY: takes a number. `drop` undoes it if it worked.
        let exact = unsafe { timeBeginPeriod(TICK) } == 0;
        never_throttle();
        Self {
            exact,
            stays_here: PhantomData,
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if self.exact {
            // SAFETY: undoes the one in `new`, with the same number.
            unsafe { timeEndPeriod(TICK) };
        }
        // SAFETY: takes a flag, which alone takes the others back.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// Since the last key, click or movement.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the pointer is to a live record that says its size.
    if !unsafe { GetLastInputInfo(&raw mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // SAFETY: takes nothing. Both numbers start over after 49 days.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(now.wrapping_sub(last.dwTime).into())
}

/// Windows 11 takes the fine clock, and the fast cores, from a program that
/// shows no window, which is what farhand does on a PC that is looked at.
/// Never undone: it costs nothing while farhand waits.
fn never_throttle() {
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    // Windows 10 knows only the first of the two.
    for mask in [
        speed | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        speed,
    ] {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            // What is in this and not in the other is never throttled.
            ControlMask: mask,
            StateMask: 0,
        };
        // SAFETY: the handle is this process's own, and the pointer and the
        // size are those of a live record of the kind that is named.
        let done = unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of_val(&state) as u32,
            )
        };
        if done.is_ok() {
            return;
        }
    }
}

#[cfg(test)]
#[path = "awake_tests.rs"]
mod tests;
