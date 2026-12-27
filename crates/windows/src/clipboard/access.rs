//! Taking things off the clipboard and putting them there, once it is ours
//! for a moment.

use std::ffi::c_void;
use std::thread::sleep;
use std::time::Duration;

use farhand_platform::Result;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::core::{PCWSTR, w};

use crate::errors::failed;

pub const TEXT: u32 = CF_UNICODETEXT.0 as u32;
pub const FILES: u32 = CF_HDROP.0 as u32;
pub const DIB: u32 = CF_DIB.0 as u32;
pub const DIB_V5: u32 = CF_DIBV5.0 as u32;

/// The numbers Windows gives to kinds that only have a name. They hold until
/// it restarts.
#[derive(Debug, Clone, Copy)]
pub struct Named {
    pub html: u32,
    pub png: u32,
    /// There at all, any of these marks a secret.
    secret: [u32; 2],
    /// These hold a number, and 0 marks what isn't to leave this PC.
    allowed: [u32; 2],
}

impl Named {
    pub fn register() -> Self {
        let number = |name: PCWSTR| {
            // SAFETY: the names are constants with a zero at their end.
            unsafe { RegisterClipboardFormatW(name) }
        };
        Self {
            html: number(w!("HTML Format")),
            png: number(w!("PNG")),
            secret: [
                number(w!("ExcludeClipboardContentFromMonitorProcessing")),
                number(w!("Clipboard Viewer Ignore")),
            ],
            allowed: [
                number(w!("CanIncludeInClipboardHistory")),
                number(w!("CanUploadToCloudClipboard")),
            ],
        }
    }
}

/// The clipboard, open. Nobody else can use it until this is dropped.
pub struct Open(());

impl Open {
    /// Only one program can have it open. Others are usually done in a few
    /// milliseconds, so this waits up to about half a second.
    pub fn new(window: HWND) -> Result<Self> {
        let mut wait = Duration::from_millis(2);
        loop {
            // SAFETY: the window belongs to this thread and lives on.
            match unsafe { OpenClipboard(Some(window)) } {
                Ok(()) => return Ok(Self(())),
                Err(why) if wait > Duration::from_millis(256) => {
                    return Err(failed("another program holds the clipboard", &why));
                }
                Err(_) => sleep(wait),
            }
            wait *= 2;
        }
    }

    /// Whether the program that copied asked for it to be left alone.
    pub fn is_secret(&self, named: &Named) -> bool {
        let refuses = |format: &u32| {
            has(*format)
                && self
                    .take(*format, 64)
                    .is_none_or(|bytes| bytes.iter().take(4).all(|byte| *byte == 0))
        };
        named.secret.iter().any(|format| has(*format)) || named.allowed.iter().any(refuses)
    }

    /// Whichever of the two kinds of pixels the program put there itself.
    /// Windows makes the other one, without knowing about transparency.
    pub fn pixels(&self) -> Option<u32> {
        let mut format = 0;
        loop {
            // SAFETY: takes a number, 0 to begin with and then the last one
            // it gave. The clipboard is open.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 || format == DIB || format == DIB_V5 {
                return (format != 0).then_some(format);
            }
        }
    }

    /// A copy of the bytes, unless there are none or more than `limit`. The
    /// size is looked at first, so nothing huge is ever copied.
    pub fn take(&self, format: u32, limit: usize) -> Option<Vec<u8>> {
        if !has(format) {
            return None;
        }
        // SAFETY: the clipboard is open. If the program that copied makes
        // the bytes only now, this waits for it.
        let handle = unsafe { GetClipboardData(format) }.ok()?;
        let memory = HGLOBAL(handle.0);
        // SAFETY: every kind asked for here is kept in global memory, and
        // the handle stays good while the clipboard is open. The bytes are
        // read only up to the size Windows says, and between the two calls
        // that hold them in place.
        unsafe {
            let size = GlobalSize(memory);
            if size == 0 || size > limit {
                return None;
            }
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, size).to_vec();
            // It reports an error also when all went well.
            _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    /// Replaces everything on the clipboard.
    pub fn put(&self, items: Vec<Item>) -> Result<()> {
        // SAFETY: the clipboard is open, and by a window, which owns the
        // contents from here on.
        unsafe { EmptyClipboard() }.map_err(|e| failed("the clipboard was not emptied", &e))?;
        items.into_iter().try_for_each(Item::hand_over)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: this thread opened it.
        _ = unsafe { CloseClipboard() };
    }
}

fn has(format: u32) -> bool {
    // SAFETY: takes a number. The clipboard needn't be open.
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// Bytes ready to go on the clipboard, in memory of the kind it wants.
pub struct Item {
    format: u32,
    memory: HGLOBAL,
}

// SAFETY: global memory belongs to the process, not to a thread, and `memory`
// has no other owner.
unsafe impl Send for Item {}

impl Item {
    pub fn new(format: u32, bytes: &[u8]) -> Result<Self> {
        // SAFETY: takes numbers.
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }
            .map_err(|e| failed("there is no memory for the clipboard", &e))?;
        let item = Self { format, memory };
        // SAFETY: the memory was just made with room for `bytes`, nobody else
        // knows of it, and it is held in place between the two calls.
        unsafe {
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                let why = windows::core::Error::from_thread();
                return Err(failed("there is no memory for the clipboard", &why));
            }
            start.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            // As above: its answer says nothing.
            _ = GlobalUnlock(memory);
        }
        Ok(item)
    }

    /// The clipboard must be open and emptied.
    fn hand_over(self) -> Result<()> {
        let handle = HANDLE(self.memory.0.cast::<c_void>());
        // SAFETY: the memory is movable and unlocked, as the call wants it.
        unsafe { SetClipboardData(self.format, Some(handle)) }
            .map_err(|e| failed("Windows refused what to put on the clipboard", &e))?;
        // It belongs to Windows now.
        std::mem::forget(self);
        Ok(())
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        // SAFETY: `memory` came from `GlobalAlloc` and was not handed over.
        _ = unsafe { GlobalFree(Some(self.memory)) };
    }
}
