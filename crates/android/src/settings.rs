use std::path::PathBuf;

use farhand_core::{RelayMode, Settings};
use farhand_proto::Rights;
use jni::Env;
use jni::objects::JObject;

use crate::convert::{FromJava, ToJava, from_list, int, list, number, string, text};
use crate::enums::{self, RelayKind};
use crate::error::Result;
use crate::java::JSettings;

impl ToJava for Settings {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let (relay, own_relays): (_, &[String]) = match &self.relay {
            RelayMode::Off => (RelayKind::Off, &[]),
            RelayMode::Public => (RelayKind::Public, &[]),
            RelayMode::Own(relays) => (RelayKind::Own, relays),
        };
        let device_name = string(env, &self.device_name)?;
        let own_relays = list(env, own_relays)?;
        let rights = self.new_device_rights.to_java(env)?;
        let codecs = list(env, &self.codecs)?;
        let download_dir = string(env, &self.download_dir.to_string_lossy())?;
        let settings = JSettings::new(
            env,
            &device_name,
            i32::from(self.port),
            self.discoverable,
            enums::to_java(relay),
            &own_relays,
            &rights,
            int(self.pairing_seconds),
            int(self.approval_seconds),
            i32::from(self.max_fps),
            int(self.max_kbps),
            int(self.min_kbps),
            &codecs,
            i32::from(self.frames_in_flight),
            self.sync_clipboard,
            int(self.clipboard_max_bytes),
            &download_dir,
        )?;
        Ok(settings.into())
    }
}

impl FromJava for Settings {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JSettings>(value)?;
        let device_name = value.get_device_name(env)?;
        let relay = value.get_relay(env)?;
        let own_relays = value.get_own_relays(env)?;
        let rights = value.get_new_device_rights(env)?;
        let codecs = value.get_codecs(env)?;
        let download_dir = value.get_download_dir(env)?;
        Ok(Self {
            device_name: text(env, &device_name)?,
            port: number(value.get_port(env)?, "a port: they go from 0 to 65535")?,
            discoverable: value.get_discoverable(env)?,
            relay: match enums::from_java(env, &relay)? {
                RelayKind::Off => RelayMode::Off,
                RelayKind::Public => RelayMode::Public,
                RelayKind::Own => RelayMode::Own(from_list(env, &own_relays)?),
            },
            new_device_rights: Rights::from_java(env, &rights)?,
            pairing_seconds: number(value.get_pairing_seconds(env)?, "a number of seconds")?,
            approval_seconds: number(value.get_approval_seconds(env)?, "a number of seconds")?,
            max_fps: number(value.get_max_fps(env)?, "a number of frames a second")?,
            max_kbps: number(value.get_max_kbps(env)?, "a bitrate")?,
            min_kbps: number(value.get_min_kbps(env)?, "a bitrate")?,
            codecs: from_list(env, &codecs)?,
            frames_in_flight: number(
                value.get_frames_in_flight(env)?,
                "a number of pictures on their way",
            )?,
            sync_clipboard: value.get_sync_clipboard(env)?,
            clipboard_max_bytes: number(value.get_clipboard_max_bytes(env)?, "a size")?,
            download_dir: PathBuf::from(text(env, &download_dir)?),
        })
    }
}
