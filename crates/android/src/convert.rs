//! Values between `Types.kt` and the core's own types.

use farhand_core::{NearbyDevice, PairedDevice, PairingOffer, SessionStatus, Stats};
use farhand_core::{TransferState, TransferStatus};
use farhand_proto::{
    AudioParams, ClipboardContent, Codec, DeviceId, DeviceInfo, Rights, Screen, ScreenId,
    VideoParams, VideoRequest,
};
use jni::Env;
use jni::objects::{IntoAuto as _, JByteArray, JList, JObject, JObjectArray, JString};
use jni::strings::JNIString;

use crate::enums::{self, TransferPhase};
use crate::error::{Error, Result};
use crate::java::{
    JArrays, JAudioParams, JClipboardContent, JDeviceInfo, JLong, JNearbyDevice, JPairedDevice,
    JPairingOffer, JRights, JScreen, JSessionStatus, JStats, JTransferStatus, JVideoParams,
    JVideoRequest,
};

pub trait ToJava {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>>;
}

pub trait FromJava: Sized {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self>;
}

/// Counts and times that only grow past 31 bits when something is wrong.
pub fn int(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

pub fn long(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// A number from Kotlin that has to fit a smaller or unsigned type here.
pub fn number<T: TryFrom<i32>>(value: i32, what: &str) -> Result<T> {
    T::try_from(value).map_err(|_| Error::Text(format!("{value} can't be {what}")))
}

pub fn string<'local>(env: &mut Env<'local>, text: &str) -> Result<JString<'local>> {
    Ok(JString::from_str(env, text)?)
}

pub fn optional<'local>(env: &mut Env<'local>, text: Option<&str>) -> Result<JString<'local>> {
    text.map_or_else(|| Ok(JString::null()), |text| string(env, text))
}

/// Half a surrogate pair, which Java allows, becomes replacement marks.
pub fn text(env: &Env<'_>, text: &JString<'_>) -> Result<String> {
    Ok(text.try_to_string(env)?)
}

pub fn optional_text(env: &Env<'_>, value: &JString<'_>) -> Result<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    text(env, value).map(Some)
}

pub fn device(env: &Env<'_>, id: &JString<'_>) -> Result<DeviceId> {
    let id = text(env, id)?;
    id.parse()
        .map_err(|error: farhand_proto::ParseDeviceIdError| Error::Text(error.to_string()))
}

/// Room for the references that one element and its fields need.
const ELEMENT: usize = 16;

/// An array of `class`, named in Java's spelling.
pub fn array<'local, T: ToJava>(
    env: &mut Env<'local>,
    class: &str,
    items: &[T],
) -> Result<JObjectArray<'local>> {
    let class = env.load_class(JNIString::from(class))?.auto();
    let length = i32::try_from(items.len())
        .map_err(|_| Error::Text("that list is too long for Android".into()))?;
    let array = env.new_object_array(length, &class, JObject::null())?;
    for (index, item) in items.iter().enumerate() {
        env.with_local_frame(ELEMENT, |env| -> Result<()> {
            let item = item.to_java(env)?;
            Ok(array.set_element(env, index, &item)?)
        })?;
    }
    Ok(array)
}

pub fn list<'local, T: ToJava>(env: &mut Env<'local>, items: &[T]) -> Result<JList<'local>> {
    let array = array(env, "java.lang.Object", items)?.auto();
    Ok(JArrays::as_list(env, &array)?)
}

pub fn from_list<T: FromJava>(env: &mut Env<'_>, items: &JList<'_>) -> Result<Vec<T>> {
    let items = items.iter(env)?.auto();
    let mut found = Vec::new();
    while items.has_next(env)? {
        found.push(env.with_local_frame(ELEMENT, |env| -> Result<T> {
            // `next` hides why it has none, and here it promised one.
            let item = items.next(env)?;
            let item = item.ok_or(jni::errors::Error::NullPtr("a list's element"))?;
            T::from_java(env, &item)
        })?);
    }
    Ok(found)
}

impl ToJava for String {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        Ok(string(env, self)?.into())
    }
}

impl FromJava for String {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JString>(value)?;
        text(env, &value)
    }
}

impl ToJava for Codec {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        Ok(env.new_local_ref(enums::to_java(*self))?)
    }
}

impl FromJava for Codec {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        enums::from_java(env, value)
    }
}

impl ToJava for DeviceInfo {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let name = string(env, &self.name)?;
        let version = string(env, &self.app_version)?;
        Ok(JDeviceInfo::new(env, &name, enums::to_java(self.platform), &version)?.into())
    }
}

impl ToJava for Rights {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let Self {
            view,
            control,
            clipboard,
            files,
            unattended,
            browse,
        } = *self;
        let rights = JRights::new(env, view, control, clipboard, files, unattended, browse)?;
        Ok(rights.into())
    }
}

impl FromJava for Rights {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JRights>(value)?;
        Ok(Self {
            view: value.get_view(env)?,
            control: value.get_control(env)?,
            clipboard: value.get_clipboard(env)?,
            files: value.get_files(env)?,
            unattended: value.get_unattended(env)?,
            browse: value.get_browse(env)?,
        })
    }
}

/// A screen's number may use all 32 bits. Kotlin hands it back as it got it.
pub fn screen_id(id: ScreenId) -> i32 {
    id.0.cast_signed()
}

pub fn from_screen_id(id: i32) -> ScreenId {
    ScreenId(id.cast_unsigned())
}

impl ToJava for Screen {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let name = string(env, &self.name)?;
        let (width, height) = (int(self.width), int(self.height));
        Ok(JScreen::new(env, screen_id(self.id), &name, width, height, self.primary)?.into())
    }
}

impl FromJava for Screen {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JScreen>(value)?;
        let name = value.get_name(env)?;
        Ok(Self {
            id: from_screen_id(value.get_id(env)?),
            name: text(env, &name)?,
            width: number(value.get_width(env)?, "a screen's width")?,
            height: number(value.get_height(env)?, "a screen's height")?,
            primary: value.get_primary(env)?,
        })
    }
}

impl ToJava for PairedDevice {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let id = string(env, &self.id.to_string())?;
        let name = string(env, &self.name)?;
        let rights = self.rights.to_java(env)?;
        let last_seen = match self.last_seen {
            Some(seconds) => JLong::value_of(env, long(seconds))?.into(),
            None => JObject::null(),
        };
        let platform = enums::to_java(self.platform);
        let can_wake = !self.wake.is_empty();
        let device = JPairedDevice::new(env, &id, &name, platform, &rights, &last_seen, can_wake)?;
        Ok(device.into())
    }
}

impl ToJava for NearbyDevice {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let id = string(env, &self.id.to_string())?;
        let name = string(env, &self.name)?;
        Ok(JNearbyDevice::new(env, &id, &name, self.paired)?.into())
    }
}

impl ToJava for PairingOffer {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let link = string(env, &self.link)?;
        let code = string(env, &self.code)?;
        Ok(JPairingOffer::new(env, &link, &code, int(self.seconds))?.into())
    }
}

impl ToJava for VideoRequest {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let codecs = list(env, &self.codecs)?;
        let (width, height) = self.fit.unwrap_or((0, 0));
        let request = JVideoRequest::new(
            env,
            screen_id(self.screen),
            &codecs,
            int(width),
            int(height),
            i32::from(self.max_fps),
            int(self.max_kbps),
        )?;
        Ok(request.into())
    }
}

impl FromJava for VideoRequest {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JVideoRequest>(value)?;
        let codecs = value.get_codecs(env)?;
        let width: u32 = number(value.get_fit_width(env)?, "a picture's width")?;
        let height: u32 = number(value.get_fit_height(env)?, "a picture's height")?;
        Ok(Self {
            screen: from_screen_id(value.get_screen(env)?),
            codecs: from_list(env, &codecs)?,
            fit: (width > 0 && height > 0).then_some((width, height)),
            max_fps: number(value.get_max_fps(env)?, "a number of frames a second")?,
            max_kbps: number(value.get_max_kbps(env)?, "a bitrate")?,
        })
    }
}

impl ToJava for VideoParams {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let (screen, codec) = (screen_id(self.screen), enums::to_java(self.codec));
        let (width, height) = (int(self.width), int(self.height));
        Ok(JVideoParams::new(env, screen, codec, width, height, i32::from(self.fps))?.into())
    }
}

impl FromJava for VideoParams {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JVideoParams>(value)?;
        let codec = value.get_codec(env)?;
        Ok(Self {
            screen: from_screen_id(value.get_screen(env)?),
            codec: enums::from_java(env, &codec)?,
            width: number(value.get_width(env)?, "a picture's width")?,
            height: number(value.get_height(env)?, "a picture's height")?,
            fps: number(value.get_fps(env)?, "a number of frames a second")?,
        })
    }
}

impl ToJava for AudioParams {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let rate = int(self.sample_rate);
        Ok(JAudioParams::new(env, rate, i32::from(self.channels), int(self.packet_us))?.into())
    }
}

impl FromJava for AudioParams {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JAudioParams>(value)?;
        Ok(Self {
            sample_rate: number(value.get_sample_rate(env)?, "a sample rate")?,
            channels: number(value.get_channels(env)?, "a number of channels")?,
            packet_us: number(value.get_packet_us(env)?, "a packet's length")?,
        })
    }
}

impl ToJava for ClipboardContent {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let text = optional(env, self.text.as_deref())?;
        let html = optional(env, self.html.as_deref())?;
        let png = match &self.png {
            Some(png) => env.byte_array_from_slice(png)?,
            None => JByteArray::null(),
        };
        Ok(JClipboardContent::new(env, &text, &html, &png)?.into())
    }
}

impl FromJava for ClipboardContent {
    fn from_java(env: &mut Env<'_>, value: &JObject<'_>) -> Result<Self> {
        let value = env.as_cast::<JClipboardContent>(value)?;
        let (text, html) = (value.get_text(env)?, value.get_html(env)?);
        let png = value.get_png(env)?;
        Ok(Self {
            text: optional_text(env, &text)?,
            html: optional_text(env, &html)?,
            png: if png.is_null() {
                None
            } else {
                Some(env.convert_byte_array(&png)?)
            },
        })
    }
}

impl ToJava for SessionStatus {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let id = self.id.0.cast_signed();
        let device = string(env, &self.device.to_string())?;
        let name = string(env, &self.name)?;
        let role = enums::to_java(self.role);
        Ok(JSessionStatus::new(env, id, &device, &name, role, long(self.since))?.into())
    }
}

impl ToJava for TransferStatus {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let device = string(env, &self.device.to_string())?;
        let name = string(env, &self.name)?;
        let (phase, detail) = match &self.state {
            TransferState::Running => (TransferPhase::Running, None),
            TransferState::Done(path) => (
                TransferPhase::Done,
                path.as_ref().map(|path| path.to_string_lossy()),
            ),
            TransferState::Failed(why) => (TransferPhase::Failed, Some(why.into())),
        };
        let detail = optional(env, detail.as_deref())?;
        let status = JTransferStatus::new(
            env,
            self.id.0.cast_signed(),
            &device,
            enums::to_java(self.direction),
            &name,
            long(self.size),
            long(self.done),
            enums::to_java(phase),
            &detail,
        )?;
        Ok(status.into())
    }
}

impl ToJava for Stats {
    fn to_java<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let stats = JStats::new(
            env,
            self.fps,
            int(self.kbps),
            int(self.round_trip_us),
            int(self.encode_us),
            int(self.network_us),
            int(self.glass_us),
            int(self.glass_worst_us),
            self.relayed,
        )?;
        Ok(stats.into())
    }
}
