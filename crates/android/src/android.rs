use jni::Env;
use jni::objects::JObject;

use crate::error::Result;

/// Lets iroh ask Android for the network's DNS servers. It keeps the app's
/// context until the process ends.
#[cfg(target_os = "android")]
pub fn give_context(env: &mut Env<'_>, context: &JObject<'_>) -> Result<()> {
    use std::sync::{Mutex, PoisonError};

    static GIVEN: Mutex<bool> = Mutex::new(false);
    let mut given = GIVEN.lock().unwrap_or_else(PoisonError::into_inner);
    // A second node in the same process: ndk-context takes only one.
    if *given {
        return Ok(());
    }
    let vm = env.get_java_vm()?.get_raw();
    let context = env.new_global_ref(context)?.into_raw();
    // SAFETY: `vm` is the process's JVM. `context` is a global reference that
    // nothing deletes. `given` makes this happen once, and nothing in iroh
    // reads it before the first node starts, which waits for this.
    unsafe { ndk_context::initialize_android_context(vm.cast(), context.cast()) };
    *given = true;
    Ok(())
}

/// A JVM on a PC, for the checks, has no such context.
#[cfg(not(target_os = "android"))]
pub fn give_context(_env: &mut Env<'_>, _context: &JObject<'_>) -> Result<()> {
    Ok(())
}
