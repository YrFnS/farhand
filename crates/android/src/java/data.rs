//! `Types.kt`: what is passed back and forth.
#![expect(
    clippy::too_many_arguments,
    reason = "constructors take what the Kotlin data classes hold"
)]

use jni::bind_java_type;

bind_java_type! {
    pub JDeviceInfo => com.yrfns.farhand.core.DeviceInfo,
    constructors {
        fn new(name: JString, platform: com.yrfns.farhand.core.Platform, app_version: JString),
    },
}

bind_java_type! {
    pub JRights => com.yrfns.farhand.core.Rights,
    constructors {
        fn new(
            view: jboolean,
            control: jboolean,
            clipboard: jboolean,
            files: jboolean,
            unattended: jboolean,
            browse: jboolean,
        ),
    },
    methods {
        fn get_view() -> jboolean,
        fn get_control() -> jboolean,
        fn get_clipboard() -> jboolean,
        fn get_files() -> jboolean,
        fn get_unattended() -> jboolean,
        fn get_browse() -> jboolean,
    },
}

bind_java_type! {
    pub JScreen => com.yrfns.farhand.core.Screen,
    constructors {
        fn new(id: jint, name: JString, width: jint, height: jint, primary: jboolean),
    },
    methods {
        fn get_id() -> jint,
        non_null fn get_name() -> JString,
        fn get_width() -> jint,
        fn get_height() -> jint,
        fn get_primary() -> jboolean,
    },
}

bind_java_type! {
    pub JPairedDevice => com.yrfns.farhand.core.PairedDevice,
    constructors {
        fn new(
            id: JString,
            name: JString,
            platform: com.yrfns.farhand.core.Platform,
            rights: com.yrfns.farhand.core.Rights,
            last_seen: java.lang.Long,
            can_wake: jboolean,
        ),
    },
}

bind_java_type! {
    pub JNearbyDevice => com.yrfns.farhand.core.NearbyDevice,
    constructors { fn new(id: JString, name: JString, paired: jboolean) },
}

bind_java_type! {
    pub JFolder => com.yrfns.farhand.core.Folder,
    constructors { fn new(path: JString, parent: JString, entries: JList, cut: jboolean) },
}

bind_java_type! {
    pub JFolderEntry => com.yrfns.farhand.core.FolderEntry,
    constructors { fn new(name: JString, path: JString, folder: jboolean, size: jlong) },
}

bind_java_type! {
    pub JPlace => com.yrfns.farhand.core.Place,
    methods {
        non_null fn get_name() -> JString,
        non_null fn get_path() -> JString,
    },
}

bind_java_type! {
    pub JPairingOffer => com.yrfns.farhand.core.PairingOffer,
    constructors { fn new(link: JString, code: JString, seconds: jint) },
}

bind_java_type! {
    pub JVideoRequest => com.yrfns.farhand.core.VideoRequest,
    constructors {
        fn new(
            screen: jint,
            codecs: JList,
            fit_width: jint,
            fit_height: jint,
            max_fps: jint,
            max_kbps: jint,
        ),
    },
    methods {
        fn get_screen() -> jint,
        non_null fn get_codecs() -> JList,
        fn get_fit_width() -> jint,
        fn get_fit_height() -> jint,
        fn get_max_fps() -> jint,
        fn get_max_kbps() -> jint,
    },
}

bind_java_type! {
    pub JVideoParams => com.yrfns.farhand.core.VideoParams,
    constructors {
        fn new(
            screen: jint,
            codec: com.yrfns.farhand.core.Codec,
            width: jint,
            height: jint,
            fps: jint,
        ),
    },
    methods {
        fn get_screen() -> jint,
        non_null fn get_codec() -> com.yrfns.farhand.core.Codec,
        fn get_width() -> jint,
        fn get_height() -> jint,
        fn get_fps() -> jint,
    },
}

bind_java_type! {
    pub JAudioParams => com.yrfns.farhand.core.AudioParams,
    constructors { fn new(sample_rate: jint, channels: jint, packet_us: jint) },
    methods {
        fn get_sample_rate() -> jint,
        fn get_channels() -> jint,
        fn get_packet_us() -> jint,
    },
}

bind_java_type! {
    pub JClipboardContent => com.yrfns.farhand.core.ClipboardContent,
    constructors { fn new(text: JString, html: JString, png: jbyte[]) },
    methods {
        fn get_text() -> JString,
        fn get_html() -> JString,
        fn get_png() -> jbyte[],
    },
}

bind_java_type! {
    pub JSessionStatus => com.yrfns.farhand.core.SessionStatus,
    constructors {
        fn new(
            id: jlong,
            device: JString,
            name: JString,
            role: com.yrfns.farhand.core.Role,
            since: jlong,
        ),
    },
}

bind_java_type! {
    pub JTransferStatus => com.yrfns.farhand.core.TransferStatus,
    constructors {
        fn new(
            id: jlong,
            device: JString,
            direction: com.yrfns.farhand.core.Direction,
            name: JString,
            size: jlong,
            done: jlong,
            phase: com.yrfns.farhand.core.TransferPhase,
            detail: JString,
        ),
    },
}

bind_java_type! {
    pub JStats => com.yrfns.farhand.core.Stats,
    constructors {
        fn new(
            fps: jfloat,
            kbps: jint,
            round_trip_us: jint,
            encode_us: jint,
            network_us: jint,
            glass_us: jint,
            glass_worst_us: jint,
            relayed: jboolean,
        ),
    },
}

bind_java_type! {
    pub JSettings => com.yrfns.farhand.core.Settings,
    constructors {
        fn new(
            device_name: JString,
            port: jint,
            discoverable: jboolean,
            relay: com.yrfns.farhand.core.RelayMode,
            own_relays: JList,
            new_device_rights: com.yrfns.farhand.core.Rights,
            pairing_seconds: jint,
            approval_seconds: jint,
            max_fps: jint,
            max_kbps: jint,
            min_kbps: jint,
            codecs: JList,
            frames_in_flight: jint,
            sync_clipboard: jboolean,
            clipboard_max_bytes: jint,
            download_dir: JString,
        ),
    },
    methods {
        non_null fn get_device_name() -> JString,
        fn get_port() -> jint,
        fn get_discoverable() -> jboolean,
        non_null fn get_relay() -> com.yrfns.farhand.core.RelayMode,
        non_null fn get_own_relays() -> JList,
        non_null fn get_new_device_rights() -> com.yrfns.farhand.core.Rights,
        fn get_pairing_seconds() -> jint,
        fn get_approval_seconds() -> jint,
        fn get_max_fps() -> jint,
        fn get_max_kbps() -> jint,
        fn get_min_kbps() -> jint,
        non_null fn get_codecs() -> JList,
        fn get_frames_in_flight() -> jint,
        fn get_sync_clipboard() -> jboolean,
        fn get_clipboard_max_bytes() -> jint,
        non_null fn get_download_dir() -> JString,
    },
}

bind_java_type! {
    pub JEncodedPicture => com.yrfns.farhand.core.EncodedPicture,
    methods {
        non_null fn get_data() -> JByteBuffer,
        fn get_key() -> jboolean,
        fn get_captured_nanos() -> jlong,
        fn get_encoded_nanos() -> jlong,
    },
}

bind_java_type! {
    pub JEncodedSound => com.yrfns.farhand.core.EncodedSound,
    methods {
        non_null fn get_data() -> JByteBuffer,
        fn get_captured_nanos() -> jlong,
    },
}
