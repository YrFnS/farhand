//! Looking through another device's files: `nodeBrowse` and the `browser…`
//! functions of `Native.kt`, and what crosses with them.

use std::path::PathBuf;
use std::sync::Arc;

use farhand_core::{Browser, Folder};
use farhand_platform::Place;
use farhand_proto::FolderEntry;
use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::refs::LoaderContext;
use jni::sys::{jint, jlong};
use jni::{Env, bind_java_type};

use crate::convert::{FromJava, ToJava, device, int, list, long, optional, string, text};
use crate::error::{Error, Result, ThrowCoreException};
use crate::handles::{Owned, Registry};
use crate::java::{JFolder, JFolderEntry, JPlace};
use crate::node_calls::node;

static BROWSERS: Registry<Owned<Browser>> = Registry::new();

fn browser(handle: jlong) -> Result<Arc<Owned<Browser>>> {
    let ended = || Error::Core(farhand_core::Error::Ended);
    BROWSERS.get(handle).ok_or_else(ended)
}

bind_java_type! {
    pub BrowserCalls => com.yrfns.farhand.core.Native,
    native_methods_error_policy = ThrowCoreException,
    native_methods_export = false,
    native_methods {
        static fn node_browse(node: jlong, device: JString) -> jlong,
        static fn browser_list(
            browser: jlong,
            path: JString,
        ) -> com.yrfns.farhand.core.Folder,
        static fn browser_fetch(browser: jlong, paths: JString[]) -> jint,
        static fn browser_close(browser: jlong),
    },
}

pub fn load(env: &mut Env<'_>) -> Result<()> {
    BrowserCallsAPI::get(env, &LoaderContext::None)?;
    Ok(())
}

impl BrowserCallsNativeInterface for BrowserCallsAPI {
    type Error = Error;

    fn node_browse<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
    ) -> Result<jlong> {
        let node = node(handle)?;
        let browser = node.browse(device(env, &id)?)?;
        Ok(BROWSERS.open(Owned::new(browser)))
    }

    /// Waits for the other device, as `browser_fetch` does, so Kotlin calls
    /// them on a thread of its own.
    fn browser_list<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        path: JString<'local>,
    ) -> Result<JObject<'local>> {
        let browser = browser(handle)?;
        browser.list(&text(env, &path)?)?.to_java(env)
    }

    fn browser_fetch<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        paths: JObjectArray<'local, JString<'local>>,
    ) -> Result<jint> {
        let browser = browser(handle)?;
        Ok(int(browser.fetch(texts(env, &paths)?)?))
    }

    fn browser_close<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        if BROWSERS.close(handle) {
            return Ok(());
        }
        browser(handle).map(drop)
    }
}

pub fn texts<'local>(
    env: &mut Env<'local>,
    items: &JObjectArray<'local, JString<'local>>,
) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for index in 0..items.len(env)? {
        found.push(env.with_local_frame(4, |env| -> Result<_> {
            let item = items.get_element(env, index)?;
            text(env, &item)
        })?);
    }
    Ok(found)
}

impl ToJava for Folder {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let path = string(env, &self.path)?;
        let parent = optional(env, self.parent.as_deref())?;
        let entries = list(env, &self.entries)?;
        Ok(JFolder::new(env, &path, &parent, &entries, self.cut)?.into())
    }
}

impl ToJava for FolderEntry {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let name = string(env, &self.name)?;
        let path = string(env, &self.path)?;
        Ok(JFolderEntry::new(env, &name, &path, self.folder, long(self.size))?.into())
    }
}

impl FromJava for Place {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JPlace>(value)?;
        let name = value.get_name(env)?;
        let path = value.get_path(env)?;
        Ok(Self {
            name: text(env, &name)?,
            path: PathBuf::from(text(env, &path)?),
        })
    }
}
