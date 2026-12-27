//! The Kotlin classes in `android/.../core`, as Rust sees them. Each name and
//! signature is looked up once, in [`load`].

use jni::Env;
use jni::errors::Result;
use jni::refs::LoaderContext;

mod calls;
mod data;

pub use calls::*;
pub use data::*;

macro_rules! load_all {
    ($($api:ident),* $(,)?) => {
        /// Finds every class, method and constructor above and keeps them. A
        /// thread that Rust started sees only Android's own classes, so this
        /// runs while the app loads the library.
        pub fn load(env: &mut Env<'_>) -> Result<()> {
            $(env.with_local_frame(16, |env| {
                $api::get(env, &LoaderContext::None).map(drop)
            })?;)*
            Ok(())
        }
    };
}

load_all! {
    JDeviceInfoAPI, JRightsAPI, JScreenAPI, JPairedDeviceAPI, JNearbyDeviceAPI,
    JPairingOfferAPI, JFolderAPI, JFolderEntryAPI, JPlaceAPI, JVideoRequestAPI, JVideoParamsAPI, JAudioParamsAPI,
    JClipboardContentAPI, JSessionStatusAPI, JTransferStatusAPI, JStatsAPI,
    JSettingsAPI, JEncodedPictureAPI, JEncodedSoundAPI, JCoreExceptionAPI,
    JBackendExceptionAPI, JInputSinkAPI, JVideoSourceAPI, JAudioSourceAPI, JDarknessAPI,
    JClipboardAPI, JClipboardWatchAPI, JHostBackendAPI, JNodeEventsAPI,
    JViewerEventsAPI, JEnumAPI, JBufferAPI, JLongAPI, JArraysAPI, JSystemAPI,
}
