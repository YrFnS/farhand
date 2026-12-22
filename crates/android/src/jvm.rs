//! Calling Kotlin from Rust, from any thread.

use std::cell::Cell;
use std::ffi::{CString, c_void};
use std::ptr;

use farhand_platform::Error as PlatformError;
use jni::objects::JThrowable;
use jni::{Env, JNIVersion, JavaVM, sys};

use crate::enums::{self, BackendKind};
use crate::error::{Error, Result};
use crate::java::JBackendException;

/// Runs `call` with this thread known to the JVM, and frees every local
/// reference it made. What Kotlin throws comes back as an error, and nothing
/// is left pending.
pub fn call<T>(
    call: impl FnOnce(&mut Env<'_>) -> Result<T>,
) -> std::result::Result<T, PlatformError> {
    let _inside = Inside::enter();
    let vm = JavaVM::singleton().map_err(unreachable_app)?;
    // Stays attached until the thread ends: attaching for each picture would
    // make a Java thread object each time. It fails only while the thread
    // ends, and then the next line attaches for the one call.
    let _ = ATTACHED.try_with(|_| ());
    vm.attach_current_thread_for_scope(|env| {
        let result = call(env);
        Ok(result.map_err(|error| explain(env, error)))
    })
    .unwrap_or_else(|error: jni::errors::Error| Err(unreachable_app(error)))
}

fn unreachable_app(_: jni::errors::Error) -> PlatformError {
    PlatformError::Failed("the app can't be reached from its core".into())
}

/// Takes the exception, if there is one, and finds the words for it.
fn explain(env: &mut Env<'_>, error: Error) -> PlatformError {
    let thrown = env.exception_occurred();
    env.exception_clear();
    let explained = match thrown {
        Some(thrown) => explain_thrown(env, &thrown),
        None => Ok(PlatformError::Failed(error.to_string())),
    };
    explained.unwrap_or_else(|_| {
        // getMessage itself threw.
        env.exception_clear();
        PlatformError::Failed("the app failed and couldn't say why".into())
    })
}

fn explain_thrown(env: &mut Env<'_>, thrown: &JThrowable<'_>) -> Result<PlatformError> {
    let message = thrown.get_message(env)?;
    let message = if message.is_null() {
        String::from("the app failed and didn't say why")
    } else {
        message.try_to_string(env)?
    };
    // The cast refuses every other class.
    let Ok(thrown) = env.as_cast::<JBackendException>(thrown) else {
        return Ok(PlatformError::Failed(message));
    };
    let kind = thrown.get_kind(env)?;
    Ok(match enums::from_java(env, &kind)? {
        BackendKind::Unsupported => PlatformError::Unsupported(message),
        BackendKind::NotAllowed => PlatformError::NotAllowed(message),
        BackendKind::Lost => PlatformError::Lost(message),
        BackendKind::Failed => PlatformError::Failed(message),
    })
}

thread_local! {
    static ATTACHED: Attachment = Attachment::new();
    #[cfg_attr(
        target_os = "android",
        expect(
            clippy::missing_const_for_thread_local,
            reason = "it is const: rust-clippy issue 13422"
        )
    )]
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Whether this thread is in a call to Kotlin right now, however deep.
pub fn inside_kotlin() -> bool {
    DEPTH.try_with(Cell::get).unwrap_or(0) > 0
}

struct Inside;

impl Inside {
    fn enter() -> Self {
        // It fails only while the thread ends, where nobody asks any more.
        let _ = DEPTH.try_with(|depth| depth.set(depth.get() + 1));
        Self
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        let _ = DEPTH.try_with(|depth| depth.set(depth.get() - 1));
    }
}

/// A thread of the core's that the JVM knows as a daemon, so that it doesn't
/// hold up an exit. The jni crate attaches no daemons itself.
struct Attachment {
    ours: Option<JavaVM>,
}

impl Attachment {
    fn new() -> Self {
        let ours = JavaVM::singleton()
            .ok()
            .filter(|vm| matches!(vm.is_thread_attached(), Ok(false)) && attach_daemon(vm));
        Self { ours }
    }
}

impl Drop for Attachment {
    fn drop(&mut self) {
        let Some(vm) = self.ours.take() else { return };
        let raw = vm.get_raw();
        // SAFETY: `raw` is the process's one JVM. `new` attached this thread,
        // and no Java code is under a thread that is ending.
        unsafe { ((**raw).v1_4.DetachCurrentThread)(raw) };
    }
}

fn attach_daemon(vm: &JavaVM) -> bool {
    let name = std::thread::current()
        .name()
        .and_then(|name| CString::new(name).ok());
    let mut args = sys::JavaVMAttachArgs {
        version: JNIVersion::V1_6.into(),
        name: name
            .as_ref()
            .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut()),
        group: ptr::null_mut(),
    };
    let mut env = ptr::null_mut::<c_void>();
    let raw = vm.get_raw();
    // SAFETY: `raw` is the process's one JVM, and `args`, with the name it
    // points to, outlives the call.
    let result = unsafe {
        ((**raw).v1_4.AttachCurrentThreadAsDaemon)(raw, &mut env, ptr::from_mut(&mut args).cast())
    };
    result == sys::JNI_OK
}
