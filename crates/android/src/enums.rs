//! Enums cross by their place in the list, so both lists have to be the same.
//! [`load`] compares them by name and refuses to go on when they aren't.

use std::sync::OnceLock;

use farhand_core::{Direction, Role};
use farhand_proto::{
    Codec, EndReason, Platform, PointerButton, PointerLook, PowerAct, SystemKey, TouchPhase,
};
use jni::objects::{JObject, JObjectArray, JValue};
use jni::refs::Global;
use jni::signature::RuntimeMethodSignature;
use jni::strings::JNIString;
use jni::{Env, jni_str};

use crate::error::{Error, Result};
use crate::java::JEnum;

/// The part of `RelayMode` that is an enum in Kotlin too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayKind {
    Off,
    Public,
    Own,
}

/// The part of `TransferState` that is an enum in Kotlin too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferPhase {
    Running,
    Done,
    Failed,
}

/// `BackendException.Kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Unsupported,
    NotAllowed,
    Lost,
    Failed,
}

pub trait Mirror: Copy + 'static {
    /// The Kotlin class, in Java's spelling.
    const CLASS: &'static str;
    const ALL: &'static [Self];
    const NAMES: &'static [&'static str];

    fn place(self) -> usize;
    fn constants() -> &'static OnceLock<Vec<Global<JObject<'static>>>>;
}

macro_rules! mirror {
    ($($rust:ident is $class:literal { $($name:ident),* $(,)? })*) => {
        $(impl Mirror for $rust {
            const CLASS: &'static str = concat!("com.yrfns.farhand.core.", $class);
            const ALL: &'static [Self] = &[$($rust::$name),*];
            const NAMES: &'static [&'static str] = &[$(stringify!($name)),*];

            fn place(self) -> usize {
                // Stops the build when a variant is missing from the list.
                match self {
                    $($rust::$name)|* => self as usize,
                }
            }

            fn constants() -> &'static OnceLock<Vec<Global<JObject<'static>>>> {
                static CONSTANTS: OnceLock<Vec<Global<JObject<'static>>>> = OnceLock::new();
                &CONSTANTS
            }
        })*

        pub fn load(env: &mut Env<'_>) -> Result<()> {
            $(load_one::<$rust>(env)?;)*
            Ok(())
        }
    };
}

mirror! {
    Platform is "Platform" { Windows, Linux, Android }
    Codec is "Codec" { H264, Hevc }
    RelayKind is "RelayMode" { Off, Public, Own }
    Role is "Role" { Host, Viewer }
    Direction is "Direction" { Sending, Receiving }
    TransferPhase is "TransferPhase" { Running, Done, Failed }
    EndReason is "EndReason" { Closed, Stopped, NotAllowed, Unpaired, Version, Failed }
    PointerButton is "PointerButton" { Left, Right, Middle, Back, Forward }
    PointerLook is "PointerLook" {
        Arrow, Hidden, Text, Hand, Cross, Move, LeftRight, UpDown, Falling, Rising,
        Forbidden, Wait, Busy, Help,
    }
    TouchPhase is "TouchPhase" { Down, Move, Up, Cancel }
    SystemKey is "SystemKey" {
        Back, Home, Recents, Notifications, QuickSettings, Power, Wake, Lock,
        VolumeUp, VolumeDown, Mute, SecureAttention,
    }
    PowerAct is "PowerAct" { Sleep, Restart }
    BackendKind is "BackendException$Kind" { Unsupported, NotAllowed, Lost, Failed }
}

fn load_one<T: Mirror>(env: &mut Env<'_>) -> Result<()> {
    if T::constants().get().is_some() {
        return Ok(());
    }
    let constants = env.with_local_frame(32, |env| -> Result<_> {
        let class = env.load_class(JNIString::from(T::CLASS))?;
        let signature = format!("()[L{};", T::CLASS.replace('.', "/"));
        let signature = RuntimeMethodSignature::from_str(&signature)?;
        let values = env
            .call_static_method(
                &class,
                jni_str!("values"),
                signature.method_signature(),
                &[] as &[JValue<'_>],
            )?
            .l()?;
        let values = env.cast_local::<JObjectArray<JObject<'_>>>(values)?;
        let mut constants = Vec::with_capacity(T::ALL.len());
        let mut names = Vec::with_capacity(T::ALL.len());
        for index in 0..values.len(env)? {
            let value = values.get_element(env, index)?;
            constants.push(env.new_global_ref(&value)?);
            names.push(
                env.as_cast::<JEnum>(&value)?
                    .name(env)?
                    .try_to_string(env)?,
            );
        }
        if names != T::NAMES {
            let class = T::CLASS;
            return Err(Error::Text(format!(
                "{class} isn't the same in the app and in its core"
            )));
        }
        Ok(constants)
    })?;
    let _ = T::constants().set(constants);
    Ok(())
}

/// The Kotlin constant. It lives as long as the app, so nothing is to free.
pub fn to_java<T: Mirror>(value: T) -> &'static JObject<'static> {
    static NOTHING: JObject<'static> = JObject::null();
    T::constants()
        .get()
        .and_then(|constants| constants.get(value.place()))
        // Kotlin refuses a null where it expects a constant, and `load` has
        // run before anything else could.
        .map_or(&NOTHING, |constant| constant.as_obj())
}

pub fn from_java<T: Mirror>(env: &mut Env<'_>, value: &JObject<'_>) -> Result<T> {
    let place = env.as_cast::<JEnum>(value)?.ordinal(env)?;
    from_place(place)
}

pub fn from_place<T: Mirror>(place: i32) -> Result<T> {
    usize::try_from(place)
        .ok()
        .and_then(|place| T::ALL.get(place).copied())
        .ok_or_else(|| Error::Text(format!("there is no {} number {place}", T::CLASS)))
}

#[cfg(test)]
#[path = "enums_tests.rs"]
mod tests;
