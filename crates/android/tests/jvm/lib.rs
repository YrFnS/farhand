//! The Rust half of the JVM checks: it plays the core. `tests/run.sh` builds
//! this in place of the real library and runs `Checks.kt` against it.

use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::{jint, jlong};
use jni::{Env, bind_java_type};

use farhand_android::convert::text;
use farhand_android::error::{Error, Result, ThrowCoreException};

mod backend;
mod events;
mod samples;
mod things;

bind_java_type! {
    pub ChecksNative => com.yrfns.farhand.core.ChecksNative,
    native_methods_error_policy = ThrowCoreException,
    native_methods {
        // Values both ways.
        static extern fn sample(kind: JString) -> JObject,
        static extern fn echo(kind: JString, value: JObject) -> JObject,
        static extern fn enum_constant(kind: JString, place: jint) -> JObject,

        // The core using the app.
        static extern fn try_backend(
            backend: com.yrfns.farhand.core.HostBackend,
        ) -> JString[],
        static extern fn pump_host(
            backend: com.yrfns.farhand.core.HostBackend,
            pictures: jint,
        ) -> jlong,
        static extern fn pump_viewer(
            events: com.yrfns.farhand.core.ViewerEvents,
            pictures: jint,
            size: jint,
        ),
        static extern fn node_events(events: com.yrfns.farhand.core.NodeEvents),
        static extern fn viewer_events(events: com.yrfns.farhand.core.ViewerEvents),

        // Handles.
        static extern fn open_thing() -> jlong,
        static extern fn use_thing(thing: jlong, micros: jlong),
        static extern fn close_thing(thing: jlong),
        static extern fn living_things() -> jlong,
        static extern fn open_caller(events: com.yrfns.farhand.core.NodeEvents) -> jlong,
        static extern fn panic(),
    },
}

impl ChecksNativeNativeInterface for ChecksNativeAPI {
    type Error = Error;

    fn sample<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        kind: JString<'local>,
    ) -> Result<JObject<'local>> {
        let kind = text(env, &kind)?;
        samples::sample(env, &kind)
    }

    fn echo<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        kind: JString<'local>,
        value: JObject<'local>,
    ) -> Result<JObject<'local>> {
        let kind = text(env, &kind)?;
        samples::echo(env, &kind, &value)
    }

    fn enum_constant<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        kind: JString<'local>,
        place: jint,
    ) -> Result<JObject<'local>> {
        let kind = text(env, &kind)?;
        samples::enum_constant(env, &kind, place)
    }

    fn try_backend<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        backend: JObject<'local>,
    ) -> Result<JObjectArray<'local, JString<'local>>> {
        let lines = backend::try_all(env, &backend)?;
        let first = JString::null();
        let array = JObjectArray::<JString<'_>>::new(env, lines.len(), &first)?;
        for (index, line) in lines.iter().enumerate() {
            let line = JString::from_str(env, line)?;
            array.set_element(env, index, &line)?;
        }
        Ok(array)
    }

    fn pump_host<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        backend: JObject<'local>,
        pictures: jint,
    ) -> Result<jlong> {
        backend::pump(env, &backend, pictures)
    }

    fn pump_viewer<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        events: JObject<'local>,
        pictures: jint,
        size: jint,
    ) -> Result<()> {
        events::pump(env, &events, pictures, size)
    }

    fn node_events<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        events: JObject<'local>,
    ) -> Result<()> {
        events::node(env, &events)
    }

    fn viewer_events<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        events: JObject<'local>,
    ) -> Result<()> {
        events::viewer(env, &events)
    }

    fn open_thing<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<jlong> {
        Ok(things::open())
    }

    fn use_thing<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        thing: jlong,
        micros: jlong,
    ) -> Result<()> {
        things::using(thing, micros)
    }

    fn close_thing<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        thing: jlong,
    ) -> Result<()> {
        things::close(thing)
    }

    fn living_things<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<jlong> {
        Ok(things::living())
    }

    fn open_caller<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        events: JObject<'local>,
    ) -> Result<jlong> {
        things::open_caller(env, &events)
    }

    fn panic<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<()> {
        panic!("a secret that Kotlin must not see")
    }
}

/// Runs `work` on a fresh thread, as the core would, and waits for it.
fn on_a_core_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    std::thread::Builder::new()
        .name("farhand-check".into())
        .spawn(work)
        .map_err(|error| Error::Text(error.to_string()))?
        .join()
        .map_err(|_| Error::Text("the core's thread panicked".into()))
}
