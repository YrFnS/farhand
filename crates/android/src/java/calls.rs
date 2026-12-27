//! `Callbacks.kt`, the exceptions, and the few system classes in between.
#![expect(
    clippy::too_many_arguments,
    reason = "methods take what the Kotlin interfaces declare"
)]

use jni::bind_java_type;

bind_java_type! {
    pub JCoreException => com.yrfns.farhand.core.CoreException,
    is_instance_of = { JThrowable },
    constructors { fn new(message: JString) },
}

bind_java_type! {
    pub JBackendException => com.yrfns.farhand.core.BackendException,
    is_instance_of = { JThrowable },
    methods { non_null fn get_kind() -> com.yrfns.farhand.core.BackendException::Kind },
}

bind_java_type! {
    pub JInputSink => com.yrfns.farhand.core.InputSink,
    methods {
        fn pointer_to(screen: jint, x: jfloat, y: jfloat),
        fn pointer_by(dx: jfloat, dy: jfloat),
        fn button(button: com.yrfns.farhand.core.PointerButton, down: jboolean),
        fn scroll(dx: jfloat, dy: jfloat),
        fn touch(
            id: jint,
            phase: com.yrfns.farhand.core.TouchPhase,
            screen: jint,
            x: jfloat,
            y: jfloat,
        ),
        fn key(usage: jint, down: jboolean),
        fn text(text: JString),
        fn system(key: com.yrfns.farhand.core.SystemKey),
        fn release_all(),
        fn close(),
    },
}

bind_java_type! {
    pub JVideoSource => com.yrfns.farhand.core.VideoSource,
    methods {
        non_null fn params() -> com.yrfns.farhand.core.VideoParams,
        fn next(timeout_us: jlong) -> com.yrfns.farhand.core.EncodedPicture,
        fn request_key_frame(),
        fn set_bitrate(kbps: jint),
        fn set_paused(paused: jboolean),
        fn close(),
    },
}

bind_java_type! {
    pub JDarkness => com.yrfns.farhand.core.Darkness,
    methods {
        fn hold() -> JString,
        fn light(),
        fn close(),
    },
}

bind_java_type! {
    pub JAudioSource => com.yrfns.farhand.core.AudioSource,
    methods {
        non_null fn params() -> com.yrfns.farhand.core.AudioParams,
        fn next(timeout_us: jlong) -> com.yrfns.farhand.core.EncodedSound,
        fn close(),
    },
}

bind_java_type! {
    pub JClipboard => com.yrfns.farhand.core.Clipboard,
    methods {
        fn watch(on_change: com.yrfns.farhand.core.OnClipboard),
        fn set(content: com.yrfns.farhand.core.ClipboardContent),
        fn set_files(paths: JString[]),
    },
}

bind_java_type! {
    pub JClipboardWatch => com.yrfns.farhand.core.ClipboardWatch,
    constructors { fn new(watch: jlong) },
}

bind_java_type! {
    pub JHostBackend => com.yrfns.farhand.core.HostBackend,
    methods {
        non_null fn screens() -> JList,
        non_null fn open_video(
            request: com.yrfns.farhand.core.VideoRequest
        ) -> com.yrfns.farhand.core.VideoSource,
        non_null fn open_input() -> com.yrfns.farhand.core.InputSink,
        non_null fn open_audio() -> com.yrfns.farhand.core.AudioSource,
        fn clipboard() -> com.yrfns.farhand.core.Clipboard,
        non_null fn places() -> JList,
        non_null fn darken() -> com.yrfns.farhand.core.Darkness,
    },
}

bind_java_type! {
    pub JNodeEvents => com.yrfns.farhand.core.NodeEvents,
    methods {
        fn approval(id: jlong, device: JString, name: JString),
        fn approval_over(id: jlong),
        fn paired(device: com.yrfns.farhand.core.PairedDevice),
        fn pairing_failed(reason: JString),
        fn pairing_closed(),
        fn devices_changed(),
        fn nearby_changed(),
        fn session_started(session: com.yrfns.farhand.core.SessionStatus),
        fn session_ended(id: jlong, reason: com.yrfns.farhand.core.EndReason),
        fn transfer(status: com.yrfns.farhand.core.TransferStatus),
        fn files_wanted(device: JString),
        fn notice(text: JString),
    },
}

bind_java_type! {
    pub JViewerEvents => com.yrfns.farhand.core.ViewerEvents,
    methods {
        fn welcome(
            info: com.yrfns.farhand.core.DeviceInfo,
            rights: com.yrfns.farhand.core.Rights,
            screens: JList,
        ),
        fn screens(screens: JList),
        fn rights(rights: com.yrfns.farhand.core.Rights),
        fn video(params: com.yrfns.farhand.core.VideoParams),
        fn picture(seq: jlong, key: jboolean, data: JByteBuffer),
        fn video_stopped(reason: JString),
        fn audio(params: com.yrfns.farhand.core.AudioParams),
        fn audio_packet(data: JByteBuffer),
        fn audio_stopped(reason: JString),
        fn stats(stats: com.yrfns.farhand.core.Stats),
        fn pointer(look: com.yrfns.farhand.core.PointerLook),
        fn pointer_picture(
            width: jint,
            height: jint,
            hot_x: jint,
            hot_y: jint,
            scale: jint,
            data: JByteBuffer,
        ),
        fn own_screen(screen: jint),
        fn dark_screen(on: jboolean),
        fn refused(reason: JString),
        fn ended(reason: com.yrfns.farhand.core.EndReason),
    },
}

bind_java_type! {
    pub JEnum => java.lang.Enum,
    methods {
        fn ordinal() -> jint,
        non_null fn name() -> JString,
    },
}

bind_java_type! {
    pub JBuffer => java.nio.Buffer,
    methods {
        fn position() -> jint,
        fn limit() -> jint,
    },
}

bind_java_type! {
    pub JLong => java.lang.Long,
    methods { non_null static fn value_of(value: jlong) -> java.lang.Long },
}

bind_java_type! {
    pub JArrays => java.util.Arrays,
    methods { non_null static fn as_list(items: JObject[]) -> JList },
}

bind_java_type! {
    pub JSystem => java.lang.System,
    methods { static fn nano_time() -> jlong },
}
