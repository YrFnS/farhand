package com.yrfns.farhand.core

import java.nio.ByteBuffer

// The same types as `crates/core/src/api.rs` and `crates/proto`, for Kotlin.
// `crates/android` fills and reads them by field order: change both together.

enum class Platform { Windows, Linux, Android }

enum class Codec { H264, Hevc }

enum class RelayMode { Off, Public, Own }

data class DeviceInfo(val name: String, val platform: Platform, val appVersion: String)

data class Rights(
    val view: Boolean,
    val control: Boolean,
    val clipboard: Boolean,
    val files: Boolean,
    val unattended: Boolean,
    /** Look through all files here and fetch them. */
    val browse: Boolean,
)

/** What [Browser.list] found. `path` is empty for the places that everything else is in. */
data class Folder(
    val path: String,
    /** The way up, or null where there is none. */
    val parent: String?,
    /** Folders first. */
    val entries: List<FolderEntry>,
    /** There is more in it than this. */
    val cut: Boolean,
)

/** `name` is for people, and `path` goes back as it came. */
data class FolderEntry(val name: String, val path: String, val folder: Boolean, val size: Long)

/** A folder of this phone from which another device may start to look. */
data class Place(val name: String, val path: String)

data class Screen(
    val id: Int,
    val name: String,
    val width: Int,
    val height: Int,
    val primary: Boolean,
)

/** No screen of this phone's own, in [ViewerEvents.ownScreen]. */
const val NO_SCREEN = -1

/** A screen to have over there, in pixels. A `scale` of 200 makes text twice as large. */
data class ScreenShape(val width: Int, val height: Int, val scale: Int, val fps: Int)

data class PairedDevice(
    /** 64 hexadecimal digits. */
    val id: String,
    val name: String,
    val platform: Platform,
    val rights: Rights,
    /** Seconds since 1970, or null when it was never connected. */
    val lastSeen: Long?,
    /** It said how to wake it, for `Node.wake`. */
    val canWake: Boolean,
)

data class NearbyDevice(val id: String, val name: String, val paired: Boolean)

data class PairingOffer(val link: String, val code: String, val seconds: Int)

/** `fitWidth` and `fitHeight` are 0 for the screen's own size. */
data class VideoRequest(
    val screen: Int,
    val codecs: List<Codec>,
    val fitWidth: Int,
    val fitHeight: Int,
    val maxFps: Int,
    val maxKbps: Int,
)

data class VideoParams(
    val screen: Int,
    val codec: Codec,
    val width: Int,
    val height: Int,
    val fps: Int,
)

data class AudioParams(val sampleRate: Int, val channels: Int, val packetUs: Int)

data class ClipboardContent(val text: String?, val html: String?, val png: ByteArray?)

enum class Role { Host, Viewer }

data class SessionStatus(
    val id: Long,
    val device: String,
    val name: String,
    val role: Role,
    val since: Long,
)

enum class Direction { Sending, Receiving }

enum class TransferPhase { Running, Done, Failed }

data class TransferStatus(
    val id: Long,
    val device: String,
    val direction: Direction,
    val name: String,
    val size: Long,
    val done: Long,
    val phase: TransferPhase,
    /** Where it was saved, or why it failed. */
    val detail: String?,
)

enum class EndReason { Closed, Stopped, NotAllowed, Unpaired, Version, Failed }

data class Stats(
    val fps: Float,
    val kbps: Int,
    val roundTripUs: Int,
    val encodeUs: Int,
    val networkUs: Int,
    val glassUs: Int,
    val glassWorstUs: Int,
    val relayed: Boolean,
)

data class Settings(
    val deviceName: String,
    val port: Int,
    val discoverable: Boolean,
    val relay: RelayMode,
    val ownRelays: List<String>,
    val newDeviceRights: Rights,
    val pairingSeconds: Int,
    val approvalSeconds: Int,
    val maxFps: Int,
    val maxKbps: Int,
    val minKbps: Int,
    val codecs: List<Codec>,
    val framesInFlight: Int,
    val syncClipboard: Boolean,
    val clipboardMaxBytes: Int,
    val downloadDir: String,
)

enum class PointerButton { Left, Right, Middle, Back, Forward }

/** What a PC's pointer looks like. [Arrow] is also one that a program made for itself. */
enum class PointerLook {
    Arrow, Hidden, Text, Hand, Cross, Move, LeftRight, UpDown, Falling, Rising,
    Forbidden, Wait, Busy, Help,
}

enum class TouchPhase { Down, Move, Up, Cancel }

enum class SystemKey {
    Back, Home, Recents, Notifications, QuickSettings, Power, Wake, Lock,
    VolumeUp, VolumeDown, Mute, SecureAttention,
}

/** What can be done to a whole PC. Locking it is a [SystemKey]. */
enum class PowerAct { Sleep, Restart }

/**
 * One encoded picture as an Annex B stream. `data` is a direct buffer from its
 * position to its limit, and is good until the next call to `next` or until
 * the callback that brought it returns. Times are from `System.nanoTime()`.
 */
class EncodedPicture(
    val data: ByteBuffer,
    val key: Boolean,
    val capturedNanos: Long,
    val encodedNanos: Long,
)

/** One Opus packet, with the same rule for `data`. */
class EncodedSound(val data: ByteBuffer, val capturedNanos: Long)

/** The core refused or failed. The message is for people. */
class CoreException(message: String) : Exception(message)

/** Why this phone can't do what a session asks. The message is for people. */
class BackendException(val kind: Kind, message: String) : Exception(message) {
    enum class Kind { Unsupported, NotAllowed, Lost, Failed }
}
