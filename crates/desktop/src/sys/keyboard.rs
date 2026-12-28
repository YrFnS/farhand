//! The stop key and the keyboard hook. Both need a thread that waits for the
//! system's messages and does nothing else: Windows drops a hook that is slow
//! to answer.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{SyncSender, channel, sync_channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use farhand_proto::Key;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_UP, MSG, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_APP, WM_HOTKEY,
};

use super::shortcut;
use crate::app;
use crate::lang::tr;

const HOOK_ON: u32 = WM_APP + 1;
const HOOK_OFF: u32 = WM_APP + 2;
const STOP_KEY: u32 = WM_APP + 3;
const STOP_NOW: u32 = WM_APP + 4;
/// Any number: this thread has one hot key.
const ID: i32 = 1;
const PATIENCE: Duration = Duration::from_millis(500);

type OnStop = Box<dyn Fn() + Send>;

static THREAD: OnceLock<u32> = OnceLock::new();
/// The stop key as modifiers and code, until the thread takes it.
static WANTED: Mutex<(u32, u32)> = Mutex::new((0, 0));
/// Who waits to hear whether the hook is there.
static ASKED: Mutex<Option<SyncSender<bool>>> = Mutex::new(None);
/// The viewer window that has the system's own keys, or 0.
static OWNER: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Went to a viewer when they were pressed, so their release does too.
    static TAKEN: RefCell<Vec<(u32, Key)>> = const { RefCell::new(Vec::new()) };
}

/// Once, at start. `on_stop` runs on the thread that waits for the key, so it
/// works while the windows are busy.
pub fn start(on_stop: OnStop) {
    let (send, ready) = channel();
    let started = thread::Builder::new()
        .name("farhand-keys".into())
        .spawn(move || {
            let mut message = MSG::default();
            // SAFETY: `message` is a valid place to write one, and the call
            // makes the queue that `PostThreadMessageW` needs.
            let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
            // SAFETY: no conditions.
            let _ = send.send(unsafe { GetCurrentThreadId() });
            wait(&on_stop);
        });
    if started.is_ok()
        && let Ok(id) = ready.recv()
    {
        let _ = THREAD.set(id);
    }
}

fn tell(message: u32) {
    if let Some(id) = THREAD.get() {
        // SAFETY: the message carries no pointers. A thread that is gone is
        // an error, not harm.
        let _ = unsafe { PostThreadMessageW(*id, message, WPARAM(0), LPARAM(0)) };
    }
}

/// Changes the stop key. What is wrong with the text is said at once; that
/// another program has the key, a moment later.
pub fn set_stop_key(text: &str) -> Result<(), String> {
    let key = shortcut::parse(text)?;
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = key;
    tell(STOP_KEY);
    Ok(())
}

/// A number for each viewer window.
pub fn new_owner() -> u32 {
    static LAST: AtomicU32 = AtomicU32::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// Takes the system's own keys for the viewer that has the keyboard, and
/// says whether it has them. Only that one can give them back: another may
/// lose its connection meanwhile.
pub fn hook(owner: u32, on: bool) -> bool {
    if on {
        if THREAD.get().is_none() {
            return false;
        }
        OWNER.store(owner, Ordering::Release);
        let (send, answer) = sync_channel(1);
        *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(send);
        tell(HOOK_ON);
        // That thread does nothing else, so this is only for one that never
        // started.
        let took = answer.recv_timeout(PATIENCE).unwrap_or(false);
        if !took {
            _ = OWNER.compare_exchange(owner, 0, Ordering::AcqRel, Ordering::Relaxed);
        }
        return took;
    }
    if OWNER
        .compare_exchange(owner, 0, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        tell(HOOK_OFF);
    }
    false
}

fn wait(on_stop: &OnStop) {
    let mut hook: Option<HHOOK> = None;
    let mut message = MSG::default();
    // SAFETY: `message` is a valid place to write one.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        match message.message {
            WM_HOTKEY | STOP_NOW => on_stop(),
            STOP_KEY => register(),
            HOOK_ON => {
                hook = hook.or_else(install);
                let asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner).take();
                // Nobody waits any more if this took too long.
                asked.map(|asked| asked.try_send(hook.is_some()));
            }
            HOOK_OFF => {
                TAKEN.take();
                if let Some(hook) = hook.take() {
                    // SAFETY: `hook` is ours and is let go of once.
                    let _ = unsafe { UnhookWindowsHookEx(hook) };
                }
            }
            _ => {}
        }
    }
}

fn register() {
    let (modifiers, code) = *WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: no pointers. The key belongs to this thread, which waits for
    // its messages. An error only says that none was set before.
    let _ = unsafe { UnregisterHotKey(None, ID) };
    let modifiers = HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT;
    // SAFETY: as above.
    if let Err(error) = unsafe { RegisterHotKey(None, ID, modifiers, code) } {
        app::say(
            tr!(
                "The stop key doesn't work: another program has it. Pick another in the settings. ({why})",
                why = error
            ),
            true,
        );
    }
}

fn install() -> Option<HHOOK> {
    // SAFETY: asks for this program's own module, which never goes away.
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    // SAFETY: `on_key` has the signature that this kind of hook wants and
    // lives in this module. This thread reads messages, as the hook needs.
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(module.into()), 0) }.ok()
}

/// Windows waits for this before anyone gets the key: it only looks and
/// hands on.
unsafe extern "system" fn on_key(code: i32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this kind of hook and a code of 0 or more, `long`
        // points to this structure for as long as the call lasts.
        let event = unsafe { &*(long.0 as *const KBDLLHOOKSTRUCT) };
        if take(event) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on exactly what came in.
    unsafe { CallNextHookEx(None, code, wide, long) }
}

/// Which modifiers are down now, as `RegisterHotKey` counts them.
/// `win` is for when a viewer has that key, which hides it from the system.
fn held(alt: bool, win: bool) -> u32 {
    let down = |key: VIRTUAL_KEY| {
        // SAFETY: no conditions.
        unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
    };
    let win = win || down(VK_LWIN) || down(VK_RWIN);
    let when = |is: bool, bit: u32| if is { bit } else { 0 };
    // The flag is missing while Ctrl is down too.
    when(alt || down(VK_MENU), shortcut::ALT)
        | when(down(VK_CONTROL), shortcut::CONTROL)
        | when(down(VK_SHIFT), shortcut::SHIFT)
        | when(win, shortcut::WIN)
}

/// Whether the key goes to the viewer and to nobody else.
fn take(event: &KBDLLHOOKSTRUCT) -> bool {
    let up = event.flags.contains(LLKHF_UP);
    let key = TAKEN.with_borrow_mut(|taken| {
        let before = taken.iter().position(|(code, _)| *code == event.vkCode);
        if up {
            return before.map(|place| taken.swap_remove(place).1);
        }
        if before.is_some() {
            // Held down: it is over there already.
            return None;
        }
        let held = held(
            event.flags.contains(LLKHF_ALTDOWN),
            taken
                .iter()
                .any(|(_, key)| matches!(*key, Key::META_LEFT | Key::META_RIGHT)),
        );
        let stop = *WANTED.lock().unwrap_or_else(PoisonError::into_inner);
        if shortcut::is_stop(stop, event.vkCode, held) {
            // Wine makes no hot key of what a hook has seen. Stopping twice
            // does no harm.
            tell(STOP_NOW);
            return None;
        }
        let (alt, control) = (held & shortcut::ALT != 0, held & shortcut::CONTROL != 0);
        let key = shortcut::system_key(event.vkCode, alt, control)?;
        taken.push((event.vkCode, key));
        Some(key)
    });
    if let Some(key) = key {
        app::post(move |app| app.viewers.hooked(key, !up));
    }
    key.is_some() || TAKEN.with_borrow(|taken| taken.iter().any(|(code, _)| *code == event.vkCode))
}
