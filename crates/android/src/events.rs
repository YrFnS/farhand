//! What the core tells the app. A Kotlin listener that throws has only itself
//! to blame: the core goes on, and nothing is logged.

use farhand_core::{Event, Events, Stats, ViewerEvents};
use farhand_proto::{
    AudioParams, DeviceInfo, EndReason, PacketHeader, PointerLook, PointerPicture, Rights, Screen,
    ScreenId, VideoParams,
};
use jni::Env;
use jni::objects::{JByteBuffer, JObject};
use jni::refs::Global;

use crate::convert::{ToJava, list, string};
use crate::enums;
use crate::error::Result;
use crate::java::{JNodeEvents, JViewerEvents};
use crate::jvm;

/// The Kotlin `NodeEvents`.
pub struct AppEvents {
    java: Global<JNodeEvents<'static>>,
}

impl AppEvents {
    pub fn new(env: &mut Env<'_>, java: &JObject<'_>) -> Result<Self> {
        let java = env.new_cast_global_ref::<JNodeEvents<'_>>(java)?;
        Ok(Self { java })
    }
}

impl Events for AppEvents {
    fn event(&self, event: Event) {
        let java = &self.java;
        let _ = jvm::call(|env| {
            match event {
                Event::Approval { id, device, name } => {
                    let device = string(env, &device.to_string())?;
                    let name = string(env, &name)?;
                    java.approval(env, id.0.cast_signed(), &device, &name)
                }
                Event::ApprovalOver(id) => java.approval_over(env, id.0.cast_signed()),
                Event::Paired(device) => {
                    let device = device.to_java(env)?;
                    java.paired(env, &device)
                }
                Event::PairingFailed(why) => {
                    let why = string(env, &why)?;
                    java.pairing_failed(env, &why)
                }
                Event::PairingClosed => java.pairing_closed(env),
                Event::DevicesChanged => java.devices_changed(env),
                Event::NearbyChanged => java.nearby_changed(env),
                Event::SessionStarted(session) => {
                    let session = session.to_java(env)?;
                    java.session_started(env, &session)
                }
                Event::SessionEnded { id, reason } => {
                    java.session_ended(env, id.0.cast_signed(), enums::to_java(reason))
                }
                Event::Transfer(status) => {
                    let status = status.to_java(env)?;
                    java.transfer(env, &status)
                }
                Event::FilesWanted(device) => {
                    let device = string(env, &device.to_string())?;
                    java.files_wanted(env, &device)
                }
                Event::Notice(text) => {
                    let text = string(env, &text)?;
                    java.notice(env, &text)
                }
            }?;
            Ok(())
        });
    }
}

/// The Kotlin `ViewerEvents`.
pub struct Watcher {
    java: Global<JViewerEvents<'static>>,
}

impl Watcher {
    pub fn new(env: &mut Env<'_>, java: &JObject<'_>) -> Result<Self> {
        let java = env.new_cast_global_ref::<JViewerEvents<'_>>(java)?;
        Ok(Self { java })
    }

    fn tell(&self, tell: impl FnOnce(&mut Env<'_>, &JViewerEvents<'static>) -> Result<()>) {
        let _ = jvm::call(|env| tell(env, &self.java));
    }
}

impl ViewerEvents for Watcher {
    fn welcome(&self, info: &DeviceInfo, rights: &Rights, screens: &[Screen]) {
        self.tell(|env, java| {
            let info = info.to_java(env)?;
            let rights = rights.to_java(env)?;
            let screens = list(env, screens)?;
            Ok(java.welcome(env, &info, &rights, &screens)?)
        });
    }

    fn screens(&self, screens: &[Screen]) {
        self.tell(|env, java| {
            let screens = list(env, screens)?;
            Ok(java.screens(env, &screens)?)
        });
    }

    fn rights(&self, rights: &Rights) {
        self.tell(|env, java| {
            let rights = rights.to_java(env)?;
            Ok(java.rights(env, &rights)?)
        });
    }

    fn video(&self, params: &VideoParams) {
        self.tell(|env, java| {
            let params = params.to_java(env)?;
            Ok(java.video(env, &params)?)
        });
    }

    fn picture(&self, header: &PacketHeader, bytes: &[u8]) {
        self.tell(|env, java| {
            let data = borrowed(env, bytes)?;
            Ok(java.picture(env, header.seq.cast_signed(), header.key, &data)?)
        });
    }

    fn video_stopped(&self, reason: &str) {
        self.tell(|env, java| {
            let reason = string(env, reason)?;
            Ok(java.video_stopped(env, &reason)?)
        });
    }

    fn audio(&self, params: &AudioParams) {
        self.tell(|env, java| {
            let params = params.to_java(env)?;
            Ok(java.audio(env, &params)?)
        });
    }

    fn audio_packet(&self, bytes: &[u8]) {
        self.tell(|env, java| {
            let data = borrowed(env, bytes)?;
            Ok(java.audio_packet(env, &data)?)
        });
    }

    fn audio_stopped(&self, reason: &str) {
        self.tell(|env, java| {
            let reason = string(env, reason)?;
            Ok(java.audio_stopped(env, &reason)?)
        });
    }

    fn stats(&self, stats: &Stats) {
        self.tell(|env, java| {
            let stats = stats.to_java(env)?;
            Ok(java.stats(env, &stats)?)
        });
    }

    fn pointer(&self, look: PointerLook) {
        self.tell(|env, java| Ok(java.pointer(env, enums::to_java(look))?));
    }

    fn pointer_picture(&self, picture: &PointerPicture) {
        let [width, height] = [picture.width, picture.height].map(i32::from);
        let (x, y) = (picture.hot.0.into(), picture.hot.1.into());
        let scale = picture.scale.into();
        self.tell(|env, java| {
            let data = borrowed(env, &picture.rgba)?;
            Ok(java.pointer_picture(env, width, height, x, y, scale, &data)?)
        });
    }

    fn own_screen(&self, screen: Option<ScreenId>) {
        // Kotlin's `NO_SCREEN`. A host counts its screens from 0.
        let screen = screen.map_or(-1, |screen| screen.0.cast_signed());
        self.tell(|env, java| Ok(java.own_screen(env, screen)?));
    }

    fn dark_screen(&self, on: bool) {
        self.tell(|env, java| Ok(java.dark_screen(env, on)?));
    }

    fn refused(&self, reason: &str) {
        self.tell(|env, java| {
            let reason = string(env, reason)?;
            Ok(java.refused(env, &reason)?)
        });
    }

    fn ended(&self, reason: EndReason) {
        self.tell(|env, java| Ok(java.ended(env, enums::to_java(reason))?));
    }
}

/// A buffer over `bytes` themselves: a picture isn't copied on its way to the
/// decoder.
fn borrowed<'local>(env: &mut Env<'local>, bytes: &[u8]) -> Result<JByteBuffer<'local>> {
    // SAFETY: `bytes` outlives the one call that this buffer is made for.
    // Kotlin's side of the interface says that the buffer is good only until
    // that call returns, and it is only read there.
    Ok(unsafe { env.new_direct_byte_buffer(bytes.as_ptr().cast_mut(), bytes.len()) }?)
}
