//! The core for the Android app. `Native.kt` calls in here, and the core's
//! threads call the interfaces in `Callbacks.kt`.
//!
//! The modules are public only for the JVM checks in `tests/`. The app sees
//! nothing but [`JNI_OnLoad`].

use std::ffi::c_void;
use std::panic::catch_unwind;

use jni::sys::{JNI_ERR, JNI_VERSION_1_6, jint};
use jni::{Env, JavaVM, jni_str};

mod android;
pub mod backend;
mod browser_calls;
pub mod clipboard;
pub mod clock;
pub mod convert;
pub mod enums;
pub mod error;
pub mod events;
pub mod handles;
pub mod input;
pub mod java;
pub mod jvm;
mod node_calls;
mod other_calls;
pub mod qr;
pub mod settings;
mod viewer_calls;

/// Runs when Kotlin loads the library, on the thread that does it. Only here
/// are the app's own classes sure to be found. Loading fails when the Kotlin
/// and the Rust side aren't from the same build.
///
/// # Safety
/// Only the JVM calls it, with a pointer to itself.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn JNI_OnLoad(vm: *mut jni::sys::JavaVM, _: *mut c_void) -> jint {
    let loaded = catch_unwind(|| {
        // SAFETY: the caller is the JVM, and this is its pointer.
        let vm = unsafe { JavaVM::from_raw(vm) };
        vm.with_top_local_frame(|env| {
            let loaded = load(env);
            if let Err(error) = &loaded {
                // The JVM puts this into the UnsatisfiedLinkError or in its
                // place, except Android's, which only says that it failed.
                let text = jni::strings::JNIString::from(error.to_string());
                let _ = env.throw_new(jni_str!("java/lang/LinkageError"), text);
            }
            loaded
        })
    });
    match loaded {
        Ok(Ok(())) => JNI_VERSION_1_6,
        Ok(Err(_)) | Err(_) => JNI_ERR,
    }
}

fn load(env: &mut Env<'_>) -> error::Result<()> {
    java::load(env)?;
    enums::load(env)?;
    node_calls::load(env)?;
    viewer_calls::load(env)?;
    browser_calls::load(env)?;
    other_calls::load(env)
}
