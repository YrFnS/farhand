//! The `viewer…` functions of `Native.kt`.
#![expect(
    clippy::too_many_arguments,
    reason = "Kotlin's functions have that many"
)]

use std::sync::Arc;

use farhand_core::Viewer;
use farhand_proto::{InputEvent, Key, ScreenShape, VideoRequest};
use jni::objects::{JClass, JObject, JString};
use jni::refs::LoaderContext;
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, bind_java_type};

use crate::convert::{FromJava, from_screen_id, number, text};
use crate::enums::from_place;
use crate::error::{Error, Result, ThrowCoreException};
use crate::handles::Owned;
use crate::node_calls::VIEWERS;

fn viewer(handle: jlong) -> Result<Arc<Owned<Viewer>>> {
    let ended = || Error::Core(farhand_core::Error::Ended);
    VIEWERS.get(handle).ok_or_else(ended)
}

fn input(handle: jlong, event: InputEvent) -> Result<()> {
    viewer(handle)?.input(event);
    Ok(())
}

bind_java_type! {
    pub ViewerCalls => com.yrfns.farhand.core.Native,
    native_methods_error_policy = ThrowCoreException,
    native_methods_export = false,
    native_methods {
        static fn viewer_id(viewer: jlong) -> jlong,
        static fn viewer_start_video(
            viewer: jlong,
            request: com.yrfns.farhand.core.VideoRequest,
        ),
        static fn viewer_stop_video(viewer: jlong),
        static fn viewer_request_key_frame(viewer: jlong),
        static fn viewer_shown(viewer: jlong, seq: jlong),
        static fn viewer_set_audio(viewer: jlong, on: jboolean),
        static fn viewer_set_pointer_apart(viewer: jlong, apart: jboolean),
        static fn viewer_set_own_screen(
            viewer: jlong,
            width: jint,
            height: jint,
            scale: jint,
            fps: jint,
        ),
        static fn viewer_drop_own_screen(viewer: jlong),
        static fn viewer_set_dark_screen(viewer: jlong, on: jboolean),
        static fn viewer_pick_files(viewer: jlong),
        static fn viewer_power(viewer: jlong, act: jint),
        static fn viewer_pointer_to(viewer: jlong, screen: jint, x: jfloat, y: jfloat),
        static fn viewer_pointer_by(viewer: jlong, dx: jfloat, dy: jfloat),
        static fn viewer_button(viewer: jlong, button: jint, down: jboolean),
        static fn viewer_scroll(viewer: jlong, dx: jfloat, dy: jfloat),
        static fn viewer_touch(
            viewer: jlong,
            id: jint,
            phase: jint,
            screen: jint,
            x: jfloat,
            y: jfloat,
        ),
        static fn viewer_key(viewer: jlong, usage: jint, down: jboolean),
        static fn viewer_text(viewer: jlong, text: JString),
        static fn viewer_system(viewer: jlong, key: jint),
        static fn viewer_release_all(viewer: jlong),
        static fn viewer_close(viewer: jlong),
    },
}

pub fn load(env: &mut Env<'_>) -> Result<()> {
    ViewerCallsAPI::get(env, &LoaderContext::None)?;
    Ok(())
}

impl ViewerCallsNativeInterface for ViewerCallsAPI {
    type Error = Error;

    fn viewer_id<'local>(
        _env: &mut Env<'local>,
        _: JClass<'local>,
        handle: jlong,
    ) -> Result<jlong> {
        Ok(viewer(handle)?.id().0.cast_signed())
    }

    fn viewer_start_video<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        request: JObject<'local>,
    ) -> Result<()> {
        let viewer = viewer(handle)?;
        Ok(viewer.start_video(VideoRequest::from_java(env, &request)?)?)
    }

    fn viewer_stop_video<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        viewer(handle)?.stop_video();
        Ok(())
    }

    fn viewer_request_key_frame<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        viewer(handle)?.request_key_frame();
        Ok(())
    }

    fn viewer_shown<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        seq: jlong,
    ) -> Result<()> {
        viewer(handle)?.shown(seq.cast_unsigned());
        Ok(())
    }

    fn viewer_set_audio<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        on: jboolean,
    ) -> Result<()> {
        viewer(handle)?.set_audio(on);
        Ok(())
    }

    fn viewer_set_pointer_apart<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        apart: jboolean,
    ) -> Result<()> {
        viewer(handle)?.set_pointer_apart(apart);
        Ok(())
    }

    /// The host has the last word on every number, so odd ones only have to
    /// survive the way there.
    fn viewer_set_own_screen<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        width: jint,
        height: jint,
        scale: jint,
        fps: jint,
    ) -> Result<()> {
        let side = |side: jint| u32::try_from(side).unwrap_or(0);
        let small = |number: jint| u16::try_from(number).unwrap_or(0);
        viewer(handle)?.set_own_screen(Some(ScreenShape {
            width: side(width),
            height: side(height),
            scale: small(scale),
            fps: small(fps),
        }));
        Ok(())
    }

    fn viewer_drop_own_screen<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        viewer(handle)?.set_own_screen(None);
        Ok(())
    }

    fn viewer_set_dark_screen<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        on: jboolean,
    ) -> Result<()> {
        viewer(handle)?.set_dark_screen(on);
        Ok(())
    }

    fn viewer_pick_files<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        viewer(handle)?.pick_files();
        Ok(())
    }

    fn viewer_power<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        act: jint,
    ) -> Result<()> {
        viewer(handle)?.power(from_place(act)?);
        Ok(())
    }

    fn viewer_pointer_to<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        screen: jint,
        x: jfloat,
        y: jfloat,
    ) -> Result<()> {
        let screen = from_screen_id(screen);
        input(handle, InputEvent::PointerTo { screen, x, y })
    }

    fn viewer_pointer_by<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        dx: jfloat,
        dy: jfloat,
    ) -> Result<()> {
        input(handle, InputEvent::PointerBy { dx, dy })
    }

    fn viewer_button<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        button: jint,
        down: jboolean,
    ) -> Result<()> {
        let button = from_place(button)?;
        input(handle, InputEvent::Button { button, down })
    }

    fn viewer_scroll<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        dx: jfloat,
        dy: jfloat,
    ) -> Result<()> {
        input(handle, InputEvent::Scroll { dx, dy })
    }

    fn viewer_touch<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        id: jint,
        phase: jint,
        screen: jint,
        x: jfloat,
        y: jfloat,
    ) -> Result<()> {
        let event = InputEvent::Touch {
            id: number(id, "a finger's number: they go from 0 to 255")?,
            phase: from_place(phase)?,
            screen: from_screen_id(screen),
            x,
            y,
        };
        input(handle, event)
    }

    fn viewer_key<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        usage: jint,
        down: jboolean,
    ) -> Result<()> {
        let key = Key(number(usage, "a key's number")?);
        input(handle, InputEvent::Key { key, down })
    }

    fn viewer_text<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        value: JString<'local>,
    ) -> Result<()> {
        input(handle, InputEvent::Text(text(env, &value)?))
    }

    fn viewer_system<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
        key: jint,
    ) -> Result<()> {
        input(handle, InputEvent::System(from_place(key)?))
    }

    fn viewer_release_all<'local>(
        _env: &mut Env<'local>,
        _class: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        input(handle, InputEvent::ReleaseAll)
    }

    fn viewer_close<'local>(
        _env: &mut Env<'local>,
        _: JClass<'local>,
        handle: jlong,
    ) -> Result<()> {
        if VIEWERS.close(handle) {
            return Ok(());
        }
        viewer(handle).map(drop)
    }
}
