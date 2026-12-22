use std::marker::PhantomData;

use farhand_platform::Result;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use crate::errors::failed;

/// Keeps COM ready on the thread that made it, and so can't leave it. Keep it
/// in the last field: the COM objects before it must go first.
pub struct Com {
    /// Whether it was `new` that got COM ready, which `drop` then undoes.
    ours: bool,
    stays_here: PhantomData<*const ()>,
}

impl Com {
    pub fn new() -> Result<Self> {
        // SAFETY: takes no pointer and may be called on any thread.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Someone else got the thread ready in COM's other mode. What farhand
        // uses works there too, and that isn't ours to undo.
        let ours = result != RPC_E_CHANGED_MODE;
        if ours {
            result.ok().map_err(|e| failed("COM did not start", &e))?;
        }
        Ok(Self {
            ours,
            stays_here: PhantomData,
        })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.ours {
            // SAFETY: undoes the one that succeeded in `new`, on the same
            // thread, which the raw pointer in this type keeps it on.
            unsafe { CoUninitialize() };
        }
    }
}
