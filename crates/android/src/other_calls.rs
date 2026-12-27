//! The functions of `Native.kt` that need no node.

use farhand_platform::Copied;
use jni::objects::{JBooleanArray, JByteArray, JClass, JObject, JObjectArray, JString};
use jni::refs::LoaderContext;
use jni::sys::{jint, jlong};
use jni::{Env, bind_java_type};

use crate::clipboard::WATCHES;
use crate::convert::{FromJava, number, string, text};
use crate::error::{Error, Result, ThrowCoreException};
use crate::qr::{self, Luma};

bind_java_type! {
    pub OtherCalls => com.yrfns.farhand.core.Native,
    native_methods_error_policy = ThrowCoreException,
    native_methods_export = false,
    native_methods {
        static fn clipboard_changed(
            watch: jlong,
            content: com.yrfns.farhand.core.ClipboardContent,
        ),
        static fn qr_read(luma: jbyte[], width: jint, height: jint, stride: jint) -> JString,
        static fn qr_draw(text: JString) -> jboolean[][],
    },
}

pub fn load(env: &mut Env<'_>) -> Result<()> {
    OtherCallsAPI::get(env, &LoaderContext::None)?;
    Ok(())
}

impl OtherCallsNativeInterface for OtherCallsAPI {
    type Error = Error;

    /// The one call that a closed number doesn't break: Android goes on
    /// telling the app about copies after the core has stopped listening.
    fn clipboard_changed<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        watch: jlong,
        content: JObject<'local>,
    ) -> Result<()> {
        if let Some(on_change) = WATCHES.get(watch) {
            on_change(Copied::Content(FromJava::from_java(env, &content)?));
        }
        Ok(())
    }

    fn qr_read<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        luma: JByteArray<'local>,
        width: jint,
        height: jint,
        stride: jint,
    ) -> Result<JString<'local>> {
        let bytes = env.convert_byte_array(&luma)?;
        let luma = Luma::new(
            &bytes,
            number(width, "a picture's width")?,
            number(height, "a picture's height")?,
            number(stride, "the length of a picture's rows")?,
        );
        let luma = luma.ok_or_else(|| Error::Text("the picture is smaller than it says".into()))?;
        match luma.read() {
            Some(text) => string(env, &text),
            None => Ok(JString::null()),
        }
    }

    fn qr_draw<'local>(
        env: &mut Env<'local>,
        _class: JClass<'local>,
        value: JString<'local>,
    ) -> Result<JObjectArray<'local, JBooleanArray<'local>>> {
        let rows = qr::draw(&text(env, &value)?)
            .ok_or_else(|| Error::Text("that text is too long for a QR code".into()))?;
        let square =
            JObjectArray::<JBooleanArray<'_>>::new(env, rows.len(), JBooleanArray::null())?;
        for (index, row) in rows.iter().enumerate() {
            env.with_local_frame(4, |env| -> Result<()> {
                let line = env.new_boolean_array(row.len())?;
                line.set_region(env, 0, row)?;
                Ok(square.set_element(env, index, &line)?)
            })?;
        }
        Ok(square)
    }
}
