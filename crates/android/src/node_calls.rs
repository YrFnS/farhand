//! The `node…` functions of `Native.kt`.
#![expect(
    clippy::too_many_arguments,
    reason = "Kotlin's functions have that many"
)]

use std::path::PathBuf;
use std::sync::Arc;

use farhand_core::{ApprovalId, Node, NodeConfig, SessionId, Settings, TransferId, Viewer};
use farhand_proto::{ClipboardContent, Platform, Rights};
use jni::objects::{JClass, JLongArray, JObject, JObjectArray, JString};
use jni::refs::LoaderContext;
use jni::sys::{jboolean, jlong};
use jni::{Env, bind_java_type};

use crate::android::give_context;
use crate::backend::Backend;
use crate::clock::Clock;
use crate::convert::{FromJava, ToJava, array, device, string, text};
use crate::error::{Error, Result, ThrowCoreException};
use crate::events::{AppEvents, Watcher};
use crate::handles::{Owned, Registry};

static NODES: Registry<Owned<Node>> = Registry::new();
pub static VIEWERS: Registry<Owned<Viewer>> = Registry::new();

fn node(handle: jlong) -> Result<Arc<Owned<Node>>> {
    NODES
        .get(handle)
        .ok_or_else(|| Error::Text("farhand isn't running".into()))
}

bind_java_type! {
    pub NodeCalls => com.yrfns.farhand.core.Native,
    native_methods_error_policy = ThrowCoreException,
    // `load` registers them, which also checks each name and signature.
    native_methods_export = false,
    native_methods {
        static fn node_start(
            context: JObject,
            data_dir: JString,
            app_version: JString,
            first_settings: com.yrfns.farhand.core.Settings,
            backend: com.yrfns.farhand.core.HostBackend,
            events: com.yrfns.farhand.core.NodeEvents,
        ) -> jlong,
        static fn node_default_settings() -> com.yrfns.farhand.core.Settings,
        static fn node_close(node: jlong),
        static fn node_id(node: jlong) -> JString,
        static fn node_settings(node: jlong) -> com.yrfns.farhand.core.Settings,
        static fn node_set_settings(
            node: jlong,
            settings: com.yrfns.farhand.core.Settings,
        ) -> jboolean,
        static fn node_open_pairing(node: jlong) -> com.yrfns.farhand.core.PairingOffer,
        static fn node_close_pairing(node: jlong),
        static fn node_pair_with_link(node: jlong, link: JString),
        static fn node_pair_with_code(node: jlong, device: JString, code: JString),
        static fn node_nearby(node: jlong) -> com.yrfns.farhand.core.NearbyDevice[],
        static fn node_devices(node: jlong) -> com.yrfns.farhand.core.PairedDevice[],
        static fn node_set_rights(
            node: jlong,
            device: JString,
            rights: com.yrfns.farhand.core.Rights,
        ),
        static fn node_rename(node: jlong, device: JString, name: JString),
        static fn node_unpair(node: jlong, device: JString),
        static fn node_wake(node: jlong, device: JString),
        static fn node_network_changed(node: jlong),
        static fn node_answer(node: jlong, approval: jlong, yes: jboolean),
        static fn node_sessions(node: jlong) -> com.yrfns.farhand.core.SessionStatus[],
        static fn node_end(node: jlong, session: jlong),
        static fn node_stop_all(node: jlong),
        static fn node_send_files(node: jlong, device: JString, paths: JString[]) -> jlong[],
        static fn node_send_again(node: jlong, transfer: jlong) -> jlong,
        static fn node_cancel_transfer(node: jlong, transfer: jlong),
        static fn node_send_clipboard(
            node: jlong,
            device: JString,
            content: com.yrfns.farhand.core.ClipboardContent,
        ),
        static fn node_connect(
            node: jlong,
            device: JString,
            events: com.yrfns.farhand.core.ViewerEvents,
        ) -> jlong,
    },
}

pub fn load(env: &mut Env<'_>) -> Result<()> {
    NodeCallsAPI::get(env, &LoaderContext::None)?;
    Ok(())
}

impl NodeCallsNativeInterface for NodeCallsAPI {
    type Error = Error;

    fn node_start<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        context: JObject<'local>,
        data_dir: JString<'local>,
        app_version: JString<'local>,
        first_settings: JObject<'local>,
        backend: JObject<'local>,
        events: JObject<'local>,
    ) -> Result<jlong> {
        give_context(env, &context)?;
        Clock::of_the_app(env)?;
        let config = NodeConfig {
            data_dir: PathBuf::from(text(env, &data_dir)?),
            platform: Platform::Android,
            app_version: text(env, &app_version)?,
            first_settings: Settings::from_java(env, &first_settings)?,
            backend: Arc::new(Backend::new(env, &backend)?),
            events: Arc::new(AppEvents::new(env, &events)?),
        };
        Ok(NODES.open(Owned::new(Node::start(config)?)))
    }

    fn node_default_settings<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
    ) -> Result<JObject<'local>> {
        Settings::default().to_java(env)
    }

    fn node_close<'local>(_env: &mut Env<'local>, _: JClass<'local>, handle: jlong) -> Result<()> {
        if NODES.close(handle) {
            return Ok(());
        }
        node(handle).map(drop)
    }

    fn node_id<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JString<'local>> {
        let id = node(handle)?.id().to_string();
        string(env, &id)
    }

    fn node_settings<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JObject<'local>> {
        node(handle)?.settings().to_java(env)
    }

    fn node_set_settings<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        settings: JObject<'local>,
    ) -> Result<jboolean> {
        let node = node(handle)?;
        let settings = Settings::from_java(env, &settings)?;
        Ok(node.set_settings(settings)?)
    }

    fn node_open_pairing<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JObject<'local>> {
        node(handle)?.open_pairing()?.to_java(env)
    }

    fn node_close_pairing<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        node(handle)?.close_pairing();
        Ok(())
    }

    fn node_pair_with_link<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        link: JString<'local>,
    ) -> Result<()> {
        Ok(node(handle)?.pair_with_link(&text(env, &link)?)?)
    }

    fn node_pair_with_code<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        code: JString<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        Ok(node.pair_with_code(device(env, &id)?, &text(env, &code)?)?)
    }

    fn node_nearby<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JObjectArray<'local>> {
        let nearby = node(handle)?.nearby();
        array(env, "com.yrfns.farhand.core.NearbyDevice", &nearby)
    }

    fn node_devices<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JObjectArray<'local>> {
        let devices = node(handle)?.devices();
        array(env, "com.yrfns.farhand.core.PairedDevice", &devices)
    }

    fn node_set_rights<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        rights: JObject<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        Ok(node.set_rights(device(env, &id)?, Rights::from_java(env, &rights)?)?)
    }

    fn node_rename<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        name: JString<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        Ok(node.rename(device(env, &id)?, &text(env, &name)?)?)
    }

    fn node_unpair<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        Ok(node.unpair(device(env, &id)?)?)
    }

    fn node_wake<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        Ok(node.wake(device(env, &id)?)?)
    }

    fn node_network_changed<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        node(handle)?.network_changed();
        Ok(())
    }

    fn node_answer<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        approval: jlong,
        yes: jboolean,
    ) -> Result<()> {
        node(handle)?.answer(ApprovalId(approval.cast_unsigned()), yes);
        Ok(())
    }

    fn node_sessions<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<JObjectArray<'local>> {
        let sessions = node(handle)?.sessions();
        array(env, "com.yrfns.farhand.core.SessionStatus", &sessions)
    }

    fn node_end<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        session: jlong,
    ) -> Result<()> {
        node(handle)?.end(SessionId(session.cast_unsigned()));
        Ok(())
    }

    fn node_stop_all<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        node(handle)?.stop_all();
        Ok(())
    }

    fn node_send_files<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        paths: JObjectArray<'local, JString<'local>>,
    ) -> Result<JLongArray<'local>> {
        let node = node(handle)?;
        let id = device(env, &id)?;
        let mut files = Vec::new();
        for index in 0..paths.len(env)? {
            files.push(env.with_local_frame(4, |env| -> Result<_> {
                let path = paths.get_element(env, index)?;
                Ok(PathBuf::from(text(env, &path)?))
            })?);
        }
        let transfers: Vec<jlong> = node
            .send_files(id, files)?
            .into_iter()
            .map(|transfer| transfer.0.cast_signed())
            .collect();
        let numbers = env.new_long_array(transfers.len())?;
        numbers.set_region(env, 0, &transfers)?;
        Ok(numbers)
    }

    fn node_send_again<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        transfer: jlong,
    ) -> Result<jlong> {
        let again = node(handle)?.send_again(TransferId(transfer.cast_unsigned()))?;
        Ok(again.0.cast_signed())
    }

    fn node_cancel_transfer<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        transfer: jlong,
    ) -> Result<()> {
        node(handle)?.cancel_transfer(TransferId(transfer.cast_unsigned()));
        Ok(())
    }

    /// Waits for the other device, so Kotlin calls it on a thread of its own.
    fn node_send_clipboard<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        content: JObject<'local>,
    ) -> Result<()> {
        let node = node(handle)?;
        let id = device(env, &id)?;
        let content = ClipboardContent::from_java(env, &content)?;
        Ok(node.send_clipboard(id, &content)?)
    }

    fn node_connect<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: JString<'local>,
        events: JObject<'local>,
    ) -> Result<jlong> {
        let node = node(handle)?;
        let events = Arc::new(Watcher::new(env, &events)?);
        let viewer = node.connect(device(env, &id)?, events)?;
        Ok(VIEWERS.open(Owned::new(viewer)))
    }
}
