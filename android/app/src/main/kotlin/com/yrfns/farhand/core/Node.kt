package com.yrfns.farhand.core

/**
 * This phone on the network. Every call returns at once and throws
 * [CoreException] when the core refuses; what comes of it arrives through
 * [NodeEvents]. See `Node` in `crates/core/src/node.rs`.
 */
class Node private constructor(private val handle: Long) : AutoCloseable {
    val id: String get() = nodeId(handle)
    var settings: Settings
        get() = nodeSettings(handle)
        set(value) { needsRestart = nodeSetSettings(handle, value) || needsRestart }

    /** A changed setting waits for the next start. */
    var needsRestart = false
        private set

    fun openPairing(): PairingOffer = nodeOpenPairing(handle)
    fun closePairing() = nodeClosePairing(handle)
    fun pairWithLink(link: String) = nodePairWithLink(handle, link)
    fun pairWithCode(device: String, code: String) = nodePairWithCode(handle, device, code)
    fun nearby(): List<NearbyDevice> = nodeNearby(handle).asList()
    fun devices(): List<PairedDevice> = nodeDevices(handle).asList()
    fun setRights(device: String, rights: Rights) = nodeSetRights(handle, device, rights)
    fun rename(device: String, name: String) = nodeRename(handle, device, name)
    fun unpair(device: String) = nodeUnpair(handle, device)
    /** Wakes a sleeping PC on this network. Nobody answers: it shows when it can be reached. */
    fun wake(device: String) = nodeWake(handle, device)
    /** Android says that the network changed, which the core can't see by itself. */
    fun networkChanged() = nodeNetworkChanged(handle)
    fun answer(approval: Long, yes: Boolean) = nodeAnswer(handle, approval, yes)
    fun sessions(): List<SessionStatus> = nodeSessions(handle).asList()
    fun end(session: Long) = nodeEnd(handle, session)
    /** Ends every session in which this phone is controlled. */
    fun stopAll() = nodeStopAll(handle)
    fun sendFiles(device: String, paths: List<String>): LongArray =
        nodeSendFiles(handle, device, paths.toTypedArray())
    /** Sends a file again that failed, as what it was: also below its folder. Gives its new number. */
    fun sendAgain(transfer: Long): Long = nodeSendAgain(handle, transfer)
    fun cancelTransfer(transfer: Long) = nodeCancelTransfer(handle, transfer)

    /**
     * Puts a copy on the other device's clipboard, with or without a session, and says why when it
     * doesn't get there. The one call that waits for the other device: not on the main thread.
     */
    fun sendClipboard(device: String, content: ClipboardContent) = nodeSendClipboard(handle, device, content)

    /** `events` may be called before this returns. */
    fun connect(device: String, events: ViewerEvents): Viewer =
        Viewer(nodeConnect(handle, device, events))

    /** Looks through the files of another device. */
    fun browse(device: String): Browser = Browser(nodeBrowse(handle, device))

    override fun close() = nodeClose(handle)

    companion object {
        init { System.loadLibrary("farhand_android") }

        /** `context` is the application's: the core asks it about networks. */
        fun start(
            context: Any,
            dataDir: String,
            appVersion: String,
            firstSettings: Settings,
            backend: HostBackend,
            events: NodeEvents,
        ): Node = Node(nodeStart(context, dataDir, appVersion, firstSettings, backend, events))

        /** What a new install starts with, before the app fills in names. */
        fun defaultSettings(): Settings = nodeDefaultSettings()

        /** The text of a QR code in a picture's brightness plane, or null. */
        fun readQr(luma: ByteArray, width: Int, height: Int, stride: Int): String? =
            qrRead(luma, width, height, stride)

        /** A QR code as rows of dark (true) and light squares, with no border. */
        fun drawQr(text: String): Array<BooleanArray> = qrDraw(text)
    }
}

/**
 * The files of another device. What it is asked for waits for that device, and maybe for a person
 * there: not on the main thread. Files that were fetched still arrive after `close`.
 */
class Browser internal constructor(private val handle: Long) : AutoCloseable {
    /** What is in a folder there. An empty path is where to start. */
    fun list(path: String): Folder = browserList(handle, path)
    /** Fetches files, and folders with all that is in them, and says how many files come. */
    fun fetch(paths: List<String>): Int = browserFetch(handle, paths.toTypedArray())
    override fun close() = browserClose(handle)
}

/** A session this phone looks through. `close` ends it. */
class Viewer internal constructor(private val handle: Long) : InputSink {
    val id: Long get() = viewerId(handle)
    fun startVideo(request: VideoRequest) = viewerStartVideo(handle, request)
    fun stopVideo() = viewerStopVideo(handle)
    fun requestKeyFrame() = viewerRequestKeyFrame(handle)
    /** The picture with this number is on the screen now. */
    fun shown(seq: Long) = viewerShown(handle, seq)
    fun setAudio(on: Boolean) = viewerSetAudio(handle, on)
    /** Whether this phone draws the pointer, so that pictures come without it. */
    fun setPointerApart(apart: Boolean) = viewerSetPointerApart(handle, apart)
    /** Asks for a screen in this phone's own shape, or for none any more. */
    fun setOwnScreen(shape: ScreenShape?) =
        if (shape == null) viewerDropOwnScreen(handle)
        else viewerSetOwnScreen(handle, shape.width, shape.height, shape.scale, shape.fps)

    /** Whether the other device's own screen shows nothing. It locks itself when the session ends. */
    fun setDarkScreen(on: Boolean) = viewerSetDarkScreen(handle, on)

    /** Opens the other device's own window to pick files in. What is picked comes here. */
    fun pickFiles() = viewerPickFiles(handle)
    fun power(act: PowerAct) = viewerPower(handle, act.ordinal)

    override fun pointerTo(screen: Int, x: Float, y: Float) = viewerPointerTo(handle, screen, x, y)
    override fun pointerBy(dx: Float, dy: Float) = viewerPointerBy(handle, dx, dy)
    override fun button(button: PointerButton, down: Boolean) =
        viewerButton(handle, button.ordinal, down)
    override fun scroll(dx: Float, dy: Float) = viewerScroll(handle, dx, dy)
    override fun touch(id: Int, phase: TouchPhase, screen: Int, x: Float, y: Float) =
        viewerTouch(handle, id, phase.ordinal, screen, x, y)
    override fun key(usage: Int, down: Boolean) = viewerKey(handle, usage, down)
    override fun text(text: String) = viewerText(handle, text)
    override fun system(key: SystemKey) = viewerSystem(handle, key.ordinal)
    override fun releaseAll() = viewerReleaseAll(handle)
    override fun close() = viewerClose(handle)
}
