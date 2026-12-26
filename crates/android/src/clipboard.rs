use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use farhand_platform::{Clipboard, OnClipboard, Result};
use farhand_proto::ClipboardContent;
use jni::objects::{JObjectArray, JString};
use jni::refs::Global;

use crate::convert::ToJava;
use crate::handles::Registry;
use crate::java::{JClipboard, JClipboardWatch};
use crate::jvm;

/// The functions that the core wants called, by the number that Kotlin's
/// `ClipboardWatch` holds.
pub static WATCHES: Registry<OnClipboard> = Registry::new();

/// The Kotlin `Clipboard`.
pub struct Board {
    java: Global<JClipboard<'static>>,
    watch: Mutex<Option<i64>>,
}

impl Board {
    pub fn new(java: Global<JClipboard<'static>>) -> Self {
        Self {
            java,
            watch: Mutex::new(None),
        }
    }

    /// Kotlin's object may go on calling. Its number finds nothing any more.
    fn replace(&self, watch: Option<i64>) {
        let mut current = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        let old = std::mem::replace(&mut *current, watch);
        drop(current);
        if let Some(old) = old {
            WATCHES.close(old);
        }
    }
}

impl Clipboard for Board {
    fn watch(&self, on_change: OnClipboard) -> Result<()> {
        let watch = WATCHES.open(on_change);
        let started = jvm::call(|env| {
            let listener = JClipboardWatch::new(env, watch)?;
            Ok(self.java.watch(env, &listener)?)
        });
        match started {
            Ok(()) => self.replace(Some(watch)),
            Err(_) => drop(WATCHES.close(watch)),
        }
        started
    }

    fn set_files(&self, files: &[PathBuf]) -> Result<()> {
        jvm::call(|env| {
            let paths = JObjectArray::<JString<'_>>::new(env, files.len(), JString::null())?;
            for (index, file) in files.iter().enumerate() {
                let path = env.new_string(file.to_string_lossy())?;
                paths.set_element(env, index, &path)?;
                env.delete_local_ref(path);
            }
            Ok(self.java.set_files(env, &paths)?)
        })
    }

    fn set(&self, content: &ClipboardContent) -> Result<()> {
        jvm::call(|env| {
            let content = content.to_java(env)?;
            Ok(self.java.set(env, &content)?)
        })
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        self.replace(None);
    }
}
