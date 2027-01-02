//! The helper, as LocalSystem in the session at the PC's own screen. It looks
//! only while the screen is locked, nobody is signed in, or Windows asks for
//! an administrator's yes. It presses keys only in the first two.

use std::ops::ControlFlow;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, DESKTOP_CREATEWINDOW,
    DESKTOP_HOOKCONTROL, DESKTOP_JOURNALPLAYBACK, DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS,
    GetUserObjectInformationW, HDESK, OpenInputDesktop, SetThreadDesktop, UOI_NAME,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::core::{PWSTR, Result};

use crate::picture::{self, Picture};
use crate::report::{folder, say};
use crate::sign::{COLOUR, Sign};
use crate::{hands, service};

/// Each keeps up to four pictures of a few megabytes.
const MOST_VISITS: u32 = 15;
const MOST_FAILURES: u32 = 6;
const QUIET: u32 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    NobodySignedIn,
    Locked,
    /// Someone is signed in and the screen isn't locked.
    Open,
}

/// The desktop in front, for one thread.
struct Desktop(HDESK);

impl Desktop {
    fn in_front() -> Result<Self> {
        let rights = [
            DESKTOP_READOBJECTS,
            DESKTOP_WRITEOBJECTS,
            DESKTOP_CREATEWINDOW,
            DESKTOP_HOOKCONTROL,
            DESKTOP_JOURNALPLAYBACK,
        ];
        let rights = DESKTOP_ACCESS_FLAGS(rights.iter().fold(0, |all, one| all | one.0));
        // SAFETY: takes numbers. `Drop` closes the handle.
        unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, rights) }.map(Self)
    }

    fn name(&self) -> String {
        let mut name = [0_u16; 64];
        // SAFETY: the buffer is live and as large as is said.
        let asked = unsafe {
            GetUserObjectInformationW(
                HANDLE(self.0.0),
                UOI_NAME,
                Some(name.as_mut_ptr().cast()),
                size_of_val(&name) as u32,
                None,
            )
        };
        let end = name.iter().position(|unit| *unit == 0).unwrap_or(0);
        asked
            .map(|()| String::from_utf16_lossy(&name[..end]))
            .unwrap_or_default()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: opened above and closed once. It fails for one that a
        // thread is still on, which ends with that thread.
        let _ = unsafe { CloseDesktop(self.0) };
    }
}

fn state(session: u32) -> Option<State> {
    let (mut answer, mut size) = (PWSTR::null(), 0);
    // SAFETY: both pointers are live. The answer is the record asked for,
    // which is read only when it is large enough, and freed once.
    unsafe {
        WTSQuerySessionInformationW(
            None,
            session,
            WTSSessionInfoEx,
            &raw mut answer,
            &raw mut size,
        )
        .ok()?;
        let whole = size as usize >= size_of::<WTSINFOEXW>();
        let about = whole.then(|| answer.as_ptr().cast::<WTSINFOEXW>().read_unaligned());
        WTSFreeMemory(answer.as_ptr().cast());
        let about = about.filter(|about| about.Level == 1)?.Data.WTSInfoExLevel1;
        Some(if about.UserName[0] == 0 {
            State::NobodySignedIn
        } else if about.SessionFlags == 0 {
            // WTS_SESSIONSTATE_LOCK, and 1 is the other. Anything else is
            // unknown, and then no key is pressed.
            State::Locked
        } else {
            State::Open
        })
    }
}

fn real_pixels() {
    // SAFETY: takes a constant. It fails when it was set before.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn run() -> Result<()> {
    real_pixels();
    let mut session = 0;
    // SAFETY: the pointer is live.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &raw mut session) }?;
    say(&format!(
        "helper: runs in session {session}, {} after Windows started",
        service::up()
    ));
    let (mut visits, mut failures) = (0, 0);
    let mut known = None;
    loop {
        let now = now(session);
        if known.as_ref() != Some(&now) {
            say(&format!("helper: desktop \"{}\", {:?}", now.0, now.1));
            known = Some(now.clone());
            if is_ours(&now) && visits < MOST_VISITS {
                visits += 1;
                // A thread can go to another desktop only before it has a
                // window, so each visit has its own.
                let there = now.clone();
                let visit = std::thread::spawn(move || {
                    let press = there.1 != Some(State::Open) && there.1.is_some();
                    visit(press, || self::now(session) == there)
                });
                let failed = match visit.join() {
                    Ok(Ok(())) => None,
                    Ok(Err(why)) => Some(format!("failed: {why}")),
                    Err(_) => Some("broke off".to_owned()),
                };
                if let Some(how) = failed {
                    say(&format!("helper: the visit {how}"));
                    failures += 1;
                    if failures < MOST_FAILURES {
                        // Windows may have been in the middle of a change.
                        sleep(Duration::from_secs(1));
                        known = None;
                    }
                }
            }
        }
        sleep(Duration::from_millis(200));
    }
}

fn now(session: u32) -> (String, Option<State>) {
    let name = Desktop::in_front().map(|desktop| desktop.name());
    (
        name.unwrap_or_else(|why| format!("closed to us: {why}")),
        state(session),
    )
}

fn is_ours((desktop, state): &(String, Option<State>)) -> bool {
    desktop != "Default" || matches!(state, Some(State::Locked | State::NobodySignedIn))
}

pub fn here() -> Result<()> {
    real_pixels();
    let end = Instant::now() + Duration::from_secs(5);
    visit(false, || Instant::now() < end)
}

fn look(what: &str) -> Option<Picture> {
    let start = Instant::now();
    match picture::take() {
        Ok(picture) => {
            let took = start.elapsed().as_millis();
            // SAFETY: takes nothing.
            let name = format!("{}-{what}.bmp", unsafe { GetTickCount() });
            let saved = picture.save(&folder().join(&name));
            say(&format!(
                "  picture {what}: {}x{}, {}% not black, {took} ms, {}",
                picture.width,
                picture.height,
                picture.lit(),
                saved.map_or_else(|why| format!("not saved: {why}"), |()| name)
            ));
            Some(picture)
        }
        Err(why) => {
            say(&format!("  picture {what}: NONE: {why}"));
            None
        }
    }
}

/// `stays` says whether the same desktop is still in front.
fn visit(press: bool, stays: impl Fn() -> bool) -> Result<()> {
    let desktop = Desktop::in_front()?;
    // SAFETY: this thread is new and has no window, and the handle lives
    // until the thread's end.
    unsafe { SetThreadDesktop(desktop.0) }?;
    look("before");
    let sign = Sign::show("farhand trial: please wait, and don't touch anything.")?;
    if let Err(why) = &sign.key_taken {
        say(&format!("  stop key: Windows doesn't take it: {why}"));
    }
    let mut stopped = sign.live(Duration::from_millis(600));
    let first = look("sign");
    if let Some(first) = &first {
        let there = first.has(&sign.place, COLOUR);
        let answer = if there > 50 { "YES" } else { "NO" };
        say(&format!(
            "  sign above everything: {answer} ({there}% of its place)"
        ));
    }
    if press && stopped.is_none() {
        stopped = try_keys(&sign, first.as_ref(), &stays);
    }
    sign.write(
        "farhand trial: done here. You can sign in.\n\
         To try the stop key, press Ctrl+Alt+Shift+Esc first.",
    );
    while stopped.is_none() && stays() {
        stopped = sign.live(Duration::from_millis(200));
    }
    match stopped {
        Some(how) => say(&format!("  stop key: arrived {how}")),
        None => say("  stop key: not pressed, or it didn't arrive"),
    }
    drop(sign);
    // The next visit is for the next desktop.
    while stays() {
        sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// Waits until nobody has touched anything for a while, then clicks on an empty
/// spot and presses Space, either of which takes the clock away, and one digit,
/// which it wipes again.
fn try_keys(
    sign: &Sign,
    first: Option<&Picture>,
    stays: &impl Fn() -> bool,
) -> Option<&'static str> {
    if let ControlFlow::Break(stop) = wait_for_quiet(sign, stays) {
        return stop;
    }
    say(&format!(
        "  mouse: the pointer moved: {}",
        if hands::nudge() { "YES" } else { "NO" }
    ));
    let mut before = None;
    let mut clock_gone = false;
    for (what, act, wait) in [
        ("click", hands::click as fn() -> bool, 2500),
        ("space", hands::space, 2500),
        ("digit", hands::digit, 800),
    ] {
        // On the sign-in itself it would go into the password.
        if what == "space" && clock_gone {
            say("  space: not needed, the click did it");
            continue;
        }
        let sent = act();
        sleep(Duration::from_millis(100));
        let ours = hands::last_touch();
        let stop = sign.live(Duration::from_millis(wait));
        let after = look(&format!("after-{what}"));
        if let (Some(old), Some(new)) = (before.as_ref().or(first), &after) {
            let changed = new.changed(old, &sign.place);
            clock_gone = changed * 5 > new.width * new.height;
            say(&format!(
                "  {what}: Windows took it: {sent}, {changed} pixels changed"
            ));
        }
        if !stays() {
            return stop;
        }
        let done = stop.is_some() || what == "digit";
        if what != "click" && done {
            say(&format!("  wiped: {}", hands::wipe()));
        }
        if done {
            return stop;
        }
        // Not always a person: the page itself or a mouse that isn't quite
        // still does it too, and ended the trial here on its first PC.
        let later = hands::last_touch().wrapping_sub(ours);
        if later != 0 {
            say(&format!(
                "  after the {what}: something touched the PC {later} ms later. Waiting for quiet"
            ));
            if let ControlFlow::Break(stop) = wait_for_quiet(sign, stays) {
                return stop;
            }
        }
        before = after.or(before);
    }
    None
}

/// Breaks off with the stop key, when another desktop is in front, or when
/// someone goes on using the PC.
fn wait_for_quiet(sign: &Sign, stays: &impl Fn() -> bool) -> ControlFlow<Option<&'static str>> {
    let start = Instant::now();
    while quiet_for() < QUIET {
        if start.elapsed() > Duration::from_secs(60) {
            say("  keys: not tried any further, someone uses the PC");
            return ControlFlow::Break(None);
        }
        if let Some(how) = sign.live(Duration::from_millis(200)) {
            return ControlFlow::Break(Some(how));
        }
        if !stays() {
            return ControlFlow::Break(None);
        }
    }
    ControlFlow::Continue(())
}

/// For how many milliseconds nobody has touched the PC. The touch is asked for
/// first: one that came in between would look like a very old one.
fn quiet_for() -> u32 {
    let last = hands::last_touch();
    // SAFETY: takes nothing.
    unsafe { GetTickCount() }.wrapping_sub(last)
}
