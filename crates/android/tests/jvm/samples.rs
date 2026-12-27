//! One value of everything that crosses, with corners in it. `Samples.kt`
//! holds the same ones.

use std::path::PathBuf;

use farhand_android::convert::{FromJava, ToJava, list};
use farhand_android::enums::{self, BackendKind, Mirror, RelayKind, TransferPhase};
use farhand_android::error::{Error, Result};
use farhand_core::{
    Direction, Folder, NearbyDevice, PairedDevice, PairingOffer, Rates, RelayMode, Role, SessionId,
    SessionStatus, Settings, Stats, TransferId, TransferState, TransferStatus,
};
use farhand_proto::{
    AudioParams, ClipboardContent, Codec, DeviceId, DeviceInfo, EndReason, FolderEntry, MacAddress,
    Platform, PointerButton, Rights, Screen, ScreenId, SystemKey, TouchPhase, VideoParams,
    VideoRequest, WakeTarget,
};
use jni::Env;
use jni::objects::JObject;

/// Arabic, a character outside the first plane, and a NUL.
pub const NAME: &str = "هاتف 📱 a\0b";

const RIGHTS: Rights = Rights {
    view: true,
    control: false,
    clipboard: true,
    files: false,
    unattended: true,
    browse: false,
};

pub fn device() -> DeviceId {
    DeviceId([0xA5; 32])
}

pub fn info() -> DeviceInfo {
    DeviceInfo {
        name: NAME.into(),
        platform: Platform::Linux,
        app_version: "0.1.0".into(),
    }
}

pub fn screens() -> Vec<Screen> {
    let screen = |id, primary| Screen {
        id: ScreenId(id),
        name: NAME.into(),
        width: 2560,
        height: 1440,
        primary,
    };
    vec![screen(0, true), screen(u32::MAX, false)]
}

pub fn rights() -> Rights {
    RIGHTS
}

pub fn paired(last_seen: Option<u64>) -> PairedDevice {
    PairedDevice {
        id: device(),
        name: NAME.into(),
        platform: Platform::Windows,
        rights: RIGHTS,
        addresses: vec!["192.0.2.1:47800".into()],
        last_seen,
        relays: Vec::new(),
        // One that can be woken is one that was seen.
        wake: last_seen
            .map(|_| WakeTarget {
                mac: MacAddress([2, 0, 0, 0, 0, 1]),
                broadcast: vec![[192, 0, 2, 255].into()],
            })
            .into_iter()
            .collect(),
        rates: Rates::default(),
    }
}

pub fn request(fit: Option<(u32, u32)>) -> VideoRequest {
    VideoRequest {
        screen: ScreenId(3),
        codecs: vec![Codec::Hevc, Codec::H264],
        fit,
        max_fps: 60,
        max_kbps: 30_000,
    }
}

pub fn video() -> VideoParams {
    VideoParams {
        screen: ScreenId(u32::MAX),
        codec: Codec::Hevc,
        width: 1080,
        height: 2400,
        fps: 120,
    }
}

pub fn audio() -> AudioParams {
    AudioParams {
        sample_rate: 48_000,
        channels: 2,
        packet_us: 10_000,
    }
}

pub fn clipboard() -> ClipboardContent {
    ClipboardContent {
        text: Some(NAME.into()),
        html: Some("<b>x</b>".into()),
        png: Some((0..=255).collect()),
    }
}

pub fn session() -> SessionStatus {
    SessionStatus {
        id: SessionId(u64::MAX),
        device: device(),
        name: NAME.into(),
        role: Role::Viewer,
        since: 1_800_000_000,
    }
}

pub fn transfer(state: TransferState) -> TransferStatus {
    TransferStatus {
        id: TransferId(7),
        device: device(),
        direction: Direction::Receiving,
        name: NAME.into(),
        size: 5_000_000_000,
        done: 4_999_999_999,
        state,
    }
}

pub fn stats() -> Stats {
    Stats {
        fps: 59.94,
        kbps: 12_345,
        round_trip_us: 2_000,
        encode_us: 3_000,
        network_us: 4_000,
        glass_us: 5_000,
        // More than an Int holds, so Kotlin gets the most that it does.
        glass_worst_us: u32::MAX,
        relayed: true,
    }
}

fn settings() -> Settings {
    Settings {
        device_name: NAME.into(),
        port: 65_535,
        discoverable: false,
        relay: RelayMode::Own(vec!["https://relay.invalid".into(), NAME.into()]),
        new_device_rights: RIGHTS,
        pairing_seconds: 1,
        approval_seconds: 2,
        max_fps: 3,
        max_kbps: 4,
        min_kbps: 5,
        codecs: vec![Codec::H264],
        frames_in_flight: 255,
        sync_clipboard: false,
        clipboard_max_bytes: 6,
        download_dir: PathBuf::from("/tmp/هنا"),
    }
}

pub fn sample<'local>(env: &mut Env<'local>, kind: &str) -> Result<JObject<'local>> {
    match kind {
        "DeviceInfo" => info().to_java(env),
        "Rights" => RIGHTS.to_java(env),
        "Screens" => Ok(list(env, &screens())?.into()),
        "PairedDevice" => paired(Some(1_800_000_000)).to_java(env),
        "PairedDevice, never seen" => paired(None).to_java(env),
        "NearbyDevice" => NearbyDevice {
            id: device(),
            name: NAME.into(),
            paired: true,
        }
        .to_java(env),
        "Folder" => Folder {
            path: "/a".into(),
            parent: Some(String::new()),
            entries: vec![
                FolderEntry {
                    name: NAME.into(),
                    path: "/a/b".into(),
                    folder: true,
                    size: 0,
                },
                FolderEntry {
                    name: "c".into(),
                    path: "/a/c".into(),
                    folder: false,
                    size: 5_000_000_000,
                },
            ],
            cut: true,
        }
        .to_java(env),
        "Folder, the first" => Folder {
            path: String::new(),
            parent: None,
            entries: Vec::new(),
            cut: false,
        }
        .to_java(env),
        "PairingOffer" => PairingOffer {
            link: "farhand://x".into(),
            code: "123456".into(),
            seconds: 120,
        }
        .to_java(env),
        "VideoRequest" => request(Some((1280, 720))).to_java(env),
        "VideoRequest, own size" => request(None).to_java(env),
        "VideoParams" => video().to_java(env),
        "AudioParams" => audio().to_java(env),
        "ClipboardContent, empty" => ClipboardContent::default().to_java(env),
        "SessionStatus" => session().to_java(env),
        "TransferStatus, running" => transfer(TransferState::Running).to_java(env),
        "TransferStatus, sent" => transfer(TransferState::Done(None)).to_java(env),
        "TransferStatus, saved" => {
            transfer(TransferState::Done(Some("/tmp/x".into()))).to_java(env)
        }
        "TransferStatus, failed" => transfer(TransferState::Failed("no space".into())).to_java(env),
        "Stats" => stats().to_java(env),
        "Settings" => settings().to_java(env),
        _ => Err(Error::Text(format!("no sample of {kind}"))),
    }
}

/// From Kotlin and back.
pub fn echo<'local>(
    env: &mut Env<'local>,
    kind: &str,
    value: &JObject<'_>,
) -> Result<JObject<'local>> {
    fn there_and_back<'local, T: FromJava + ToJava>(
        env: &mut Env<'local>,
        value: &JObject<'_>,
    ) -> Result<JObject<'local>> {
        T::from_java(env, value)?.to_java(env)
    }
    match kind {
        "String" => there_and_back::<String>(env, value),
        "Rights" => there_and_back::<Rights>(env, value),
        "Screen" => there_and_back::<Screen>(env, value),
        "VideoRequest" => there_and_back::<VideoRequest>(env, value),
        "VideoParams" => there_and_back::<VideoParams>(env, value),
        "AudioParams" => there_and_back::<AudioParams>(env, value),
        "ClipboardContent" => there_and_back::<ClipboardContent>(env, value),
        "Settings" => there_and_back::<Settings>(env, value),
        _ => Err(Error::Text(format!("no echo of {kind}"))),
    }
}

/// The Kotlin constant at `place`, by way of the Rust one.
pub fn enum_constant<'local>(
    env: &mut Env<'local>,
    kind: &str,
    place: i32,
) -> Result<JObject<'local>> {
    fn constant<'local, T: Mirror>(env: &mut Env<'local>, place: i32) -> Result<JObject<'local>> {
        let ours: T = enums::from_place(place)?;
        let theirs = enums::to_java(ours);
        // And back once more, by the object.
        let ours: T = enums::from_java(env, theirs)?;
        Ok(env.new_local_ref(enums::to_java(ours))?)
    }
    match kind {
        "Platform" => constant::<Platform>(env, place),
        "Codec" => constant::<Codec>(env, place),
        "RelayMode" => constant::<RelayKind>(env, place),
        "Role" => constant::<Role>(env, place),
        "Direction" => constant::<Direction>(env, place),
        "TransferPhase" => constant::<TransferPhase>(env, place),
        "EndReason" => constant::<EndReason>(env, place),
        "PointerButton" => constant::<PointerButton>(env, place),
        "TouchPhase" => constant::<TouchPhase>(env, place),
        "SystemKey" => constant::<SystemKey>(env, place),
        "Kind" => constant::<BackendKind>(env, place),
        _ => Err(Error::Text(format!("no enum {kind}"))),
    }
}
