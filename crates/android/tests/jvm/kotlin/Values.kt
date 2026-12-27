package com.yrfns.farhand.core

// The other half is `samples.rs`.

internal const val NAME = "هاتف 📱 a\u0000b"
internal val DEVICE = "a5".repeat(32)
internal val RIGHTS =
    Rights(view = true, control = false, clipboard = true, files = false, unattended = true, browse = false)
internal val INFO = DeviceInfo(NAME, Platform.Linux, "0.1.0")
internal val SCREENS =
    listOf(Screen(0, NAME, 2560, 1440, true), Screen(-1, NAME, 2560, 1440, false))
internal val PAIRED = PairedDevice(DEVICE, NAME, Platform.Windows, RIGHTS, null, false)
internal val VIDEO = VideoParams(-1, Codec.Hevc, 1080, 2400, 120)
internal val AUDIO = AudioParams(48_000, 2, 10_000)
internal val SESSION = SessionStatus(-1, DEVICE, NAME, Role.Viewer, 1_800_000_000)
internal val STATS =
    Stats(59.94f, 12_345, 2_000, 3_000, 4_000, 5_000, Int.MAX_VALUE, true)
internal val SETTINGS = Settings(
    NAME, 65_535, false, RelayMode.Own, listOf("https://relay.invalid", NAME), RIGHTS,
    1, 2, 3, 4, 5, listOf(Codec.H264), 255, false, 6, "/tmp/هنا",
)
private val REQUEST =
    VideoRequest(3, listOf(Codec.Hevc, Codec.H264), 1280, 720, 60, 30_000)

internal fun transfer(phase: TransferPhase, detail: String?) = TransferStatus(
    7, DEVICE, Direction.Receiving, NAME, 5_000_000_000, 4_999_999_999, phase, detail,
)

internal fun valuesFromRust() {
    val expected = mapOf(
        "DeviceInfo" to INFO,
        "Rights" to RIGHTS,
        "Screens" to SCREENS,
        "PairedDevice" to PAIRED.copy(lastSeen = 1_800_000_000, canWake = true),
        "PairedDevice, never seen" to PAIRED,
        "NearbyDevice" to NearbyDevice(DEVICE, NAME, true),
        "Folder" to Folder(
            "/a", "", listOf(FolderEntry(NAME, "/a/b", true, 0), FolderEntry("c", "/a/c", false, 5_000_000_000)), true,
        ),
        "Folder, the first" to Folder("", null, emptyList(), false),
        "PairingOffer" to PairingOffer("farhand://x", "123456", 120),
        "VideoRequest" to REQUEST,
        "VideoRequest, own size" to REQUEST.copy(fitWidth = 0, fitHeight = 0),
        "VideoParams" to VIDEO,
        "AudioParams" to AUDIO,
        "ClipboardContent, empty" to ClipboardContent(null, null, null),
        "SessionStatus" to SESSION,
        "TransferStatus, running" to transfer(TransferPhase.Running, null),
        "TransferStatus, sent" to transfer(TransferPhase.Done, null),
        "TransferStatus, saved" to transfer(TransferPhase.Done, "/tmp/x"),
        "TransferStatus, failed" to transfer(TransferPhase.Failed, "no space"),
        "Stats" to STATS,
        "Settings" to SETTINGS,
    )
    for ((kind, value) in expected) same(value, sample(kind), kind)
    same(
        Settings(
            "farhand", 47800, true, RelayMode.Off, emptyList(), Rights(true, true, true, true, true, false),
            120, 30, 60, 30_000, 1_000, listOf(Codec.Hevc, Codec.H264), 2, true, 16 shl 20, "",
        ),
        Node.defaultSettings(),
    )
}

internal fun valuesThereAndBack() {
    val values = listOf(
        "String" to "",
        "String" to NAME,
        "String" to "x".repeat(3_000_000),
        "Rights" to RIGHTS,
        "Rights" to Rights(false, true, false, true, false, true),
        "Screen" to SCREENS[1],
        "Screen" to Screen(Int.MIN_VALUE, "", 0, Int.MAX_VALUE, true),
        "VideoRequest" to REQUEST,
        "VideoRequest" to REQUEST.copy(codecs = emptyList(), fitWidth = 0, fitHeight = 0),
        "VideoParams" to VIDEO,
        "AudioParams" to AUDIO,
        "Settings" to SETTINGS,
        "Settings" to SETTINGS.copy(relay = RelayMode.Off, ownRelays = emptyList()),
        "Settings" to SETTINGS.copy(relay = RelayMode.Public, ownRelays = emptyList()),
    )
    for ((kind, value) in values) same(value, echo(kind, value), kind)
    // A long list whose elements are made as they are read.
    val given = Given()
    val relays = object : AbstractList<String>() {
        override val size = 5_000
        override fun get(index: Int): String {
            if (index == size - 1) given.checkFreed()
            return given.remember("relay $index".toCharArray().concatToString())
        }
    }
    val back = echo("Settings", SETTINGS.copy(ownRelays = relays)) as Settings
    same(List(5_000) { "relay $it" }, back.ownRelays)
    // Half a pair, as a broken app may copy it.
    same("a\uFFFD\uFFFD\uFFFDb", echo("String", "a\uD83Db"))

    val png = ByteArray(1_000_000) { it.toByte() }
    for (content in listOf(
        ClipboardContent(NAME, "<b>x</b>", png),
        ClipboardContent("", null, null),
        ClipboardContent(null, null, ByteArray(0)),
    )) {
        val back = echo("ClipboardContent", content) as ClipboardContent
        same(content.text, back.text)
        same(content.html, back.html)
        // Arrays are only equal to themselves.
        same(content.png?.asList(), back.png?.asList())
    }
}

internal fun valuesThatDontFit() {
    val wrong = listOf(
        "70000 can't be a port" to SETTINGS.copy(port = 70_000),
        "-1 can't be a port" to SETTINGS.copy(port = -1),
        "256 can't be a number of pictures" to SETTINGS.copy(framesInFlight = 256),
        "-5 can't be a bitrate" to SETTINGS.copy(minKbps = -5),
        "-1 can't be a screen's width" to SCREENS[0].copy(width = -1),
        "300 can't be a number of channels" to AUDIO.copy(channels = 300),
        "70000 can't be a number of frames" to VIDEO.copy(fps = 70_000),
    )
    for ((why, value) in wrong) {
        throws<CoreException>(why) { echo(value.javaClass.simpleName, value) }
    }
    // The wrong class, and a list that fails while it is read.
    throws<CoreException>("understand") { echo("Rights", "not rights") }
    val broken = object : AbstractList<Codec>() {
        override val size = 1
        override fun get(index: Int): Codec = error("a secret")
    }
    throws<CoreException>("understand") { echo("VideoRequest", REQUEST.copy(codecs = broken)) }
}

internal fun enums() {
    val all = listOf(
        Platform.entries, Codec.entries, RelayMode.entries, Role.entries, Direction.entries,
        TransferPhase.entries, EndReason.entries, PointerButton.entries, TouchPhase.entries,
        SystemKey.entries, BackendException.Kind.entries,
    )
    for (entries in all) {
        val kind = entries[0].declaringJavaClass.simpleName
        entries.forEachIndexed { place, entry -> same<Any>(entry, enumConstant(kind, place)) }
        throws<CoreException>("there is no") { enumConstant(kind, entries.size) }
        throws<CoreException>("there is no") { enumConstant(kind, -1) }
    }
}
