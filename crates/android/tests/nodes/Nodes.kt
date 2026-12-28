package com.yrfns.farhand.core

import java.io.File
import java.nio.file.Files
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import kotlin.system.exitProcess

/**
 * Two real nodes in one process, over this machine's own network: they pair by
 * link, one looks at the other's Kotlin backend, and everything that a session
 * carries goes across. Run it with `tests/run.sh nodes`.
 */
fun main() {
    val folder = Files.createTempDirectory("farhand-nodes").toFile()
    try {
        Nodes(folder).run()
        println("both nodes did everything")
    } catch (error: Throwable) {
        println("FAILED")
        error.printStackTrace(System.out)
        exitProcess(1)
    } finally {
        folder.deleteRecursively()
    }
    exitProcess(0)
}

private const val PATIENCE_MS = 15_000L

/** Waits until `find` gives something, and says what was there if it doesn't. */
internal fun <T : Any> await(what: String, seen: () -> Any = { "" }, find: () -> T?): T {
    val end = System.currentTimeMillis() + PATIENCE_MS
    while (System.currentTimeMillis() < end) {
        find()?.let { return it }
        Thread.sleep(5)
    }
    throw AssertionError("no $what. There was: ${seen()}")
}

private fun ok(what: String) = println("ok      $what")

/** One device: its node, its backend and all that it was told. */
private class Device(folder: File, name: String, port: Int) : HostBackend, NodeEvents {
    val heard = CopyOnWriteArrayList<Any>()
    val hands = CopyOnWriteArrayList<String>()
    val copies = CopyOnWriteArrayList<ClipboardContent>()
    val downloads = File(folder, "$name downloads").apply { mkdirs() }

    @Volatile var copied: OnClipboard? = null

    val node = Node.start(
        context = this,
        dataDir = File(folder, "$name data").path,
        appVersion = "0.1.0",
        firstSettings = Node.defaultSettings().copy(
            deviceName = name, port = port, discoverable = false, downloadDir = downloads.path,
        ),
        backend = this,
        events = this,
    )

    inline fun <reified T : Any> hears(what: String, crossinline which: (T) -> Boolean): T =
        await(what, { heard }) { heard.filterIsInstance<T>().firstOrNull { which(it) } }

    fun hears(word: String) = hears<String>(word) { it.startsWith(word) }

    override fun screens() = listOf(Screen(4, "The only screen", 320, 200, true))
    override fun openVideo(request: VideoRequest) = Pictures(hands, request)
    override fun openInput() = object : InputSink {
        override fun pointerTo(screen: Int, x: Float, y: Float) { hands += "to $screen $x $y" }
        override fun pointerBy(dx: Float, dy: Float) { hands += "by $dx $dy" }
        override fun button(button: PointerButton, down: Boolean) { hands += "$button $down" }
        override fun scroll(dx: Float, dy: Float) { hands += "scroll $dx $dy" }
        override fun touch(id: Int, phase: TouchPhase, screen: Int, x: Float, y: Float) { hands += "finger $id $phase $x $y" }
        override fun key(usage: Int, down: Boolean) { hands += "key $usage $down" }
        override fun text(text: String) { hands += "text $text" }
        override fun system(key: SystemKey) { hands += "$key" }
        override fun releaseAll() { hands += "release" }
        override fun close() { hands += "input closed" }
    }
    override fun openAudio(): AudioSource =
        throw BackendException(BackendException.Kind.NotAllowed, "sound is off on this phone")
    override fun clipboard() = object : Clipboard {
        override fun watch(onChange: OnClipboard) { copied = onChange }
        override fun set(content: ClipboardContent) { copies += content }
        override fun setFiles(paths: Array<String>) = Unit
    }

    override fun places() = listOf(Place("Everything", File(downloads.parentFile, "files").path))

    override fun darken() = object : Darkness {
        private val over = CountDownLatch(1)
        private var lit = false
        override fun hold(): String? { over.await(); return null }
        override fun light() { lit = true; hands += "lit"; over.countDown() }
        override fun close() { if (!lit) hands += "locked"; over.countDown() }
    }.also { hands += "dark" }

    override fun approval(id: Long, device: String, name: String) { heard += id }
    override fun approvalOver(id: Long) { heard += "approvalOver" }
    override fun paired(device: PairedDevice) { heard += device }
    override fun pairingFailed(reason: String) { heard += "pairingFailed $reason" }
    override fun pairingClosed() { heard += "pairingClosed" }
    override fun devicesChanged() { heard += "devicesChanged" }
    override fun nearbyChanged() { heard += "nearbyChanged" }
    override fun sessionStarted(session: SessionStatus) { heard += session }
    override fun sessionEnded(id: Long, reason: EndReason) { heard += "sessionEnded $reason" }
    override fun transfer(status: TransferStatus) { heard += status }
    override fun filesWanted(device: String) { heard += "filesWanted $device" }
    override fun notice(text: String) { heard += "notice $text" }
}

private class Nodes(private val folder: File) {
    private val phone = Device(folder, "phone", 47_811)
    private var tablet = Device(folder, "tablet", 47_812)
    private val files = File(folder, "files").apply { mkdirs() }

    fun run() {
        pair()
        val look = Look()
        val viewer = tablet.node.connect(phone.node.id, look)
        look.viewer = viewer
        welcome(look)
        pictures(viewer, look)
        input(viewer)
        clipboard()
        sentCopy("in a session")
        asks(viewer, look)
        dark(viewer, look)
        file()
        stop(viewer, look)
        nobodyControls()
        sentCopy("without a session")
        nobodyControls()
        approval()
        nobodyControls()
        folderAgain(refusedFolder())
        browse()
        closeFromACallback()
        network()
        unpair()
        phone.node.close()
        phone.node.close()
        tablet.node.close()
        check(runCatching { phone.node.id }.exceptionOrNull() is CoreException) { "a closed node answers" }
        ok("closing, twice")
    }

    private fun pair() {
        check(phone.node.id != tablet.node.id)
        val offer = phone.node.openPairing()
        // By way of the picture that a camera would see.
        val code = Node.drawQr(offer.link)
        val side = (code.size + 8) * 4
        val luma = ByteArray(side * side) { at ->
            val (y, x) = at / side / 4 - 4 to at % side / 4 - 4
            if (code.getOrNull(y)?.getOrNull(x) == true) 20 else -30
        }
        val link = Node.readQr(luma, side, side, side)
        check(link == offer.link) { "read $link, not ${offer.link}" }
        tablet.node.pairWithLink(offer.link)
        phone.hears<PairedDevice>("pairing") { it.id == tablet.node.id && it.name == "tablet" }
        tablet.hears<PairedDevice>("pairing") { it.id == phone.node.id && it.name == "phone" }
        check(phone.node.devices().single().platform == Platform.Android)
        check(tablet.node.devices().single().id == phone.node.id)
        ok("pairing by QR code")
    }

    private fun welcome(look: Look) {
        val welcome = look.hears<List<*>>("welcome") { true }
        check(welcome[0] == DeviceInfo("phone", Platform.Android, "0.1.0")) { welcome }
        check(welcome[2] == phone.screens()) { welcome }
        phone.hears<SessionStatus>("session") { it.role == Role.Host && it.name == "tablet" }
        ok("a session")
    }

    private fun pictures(viewer: Viewer, look: Look) {
        viewer.startVideo(VideoRequest(4, listOf(Codec.Hevc, Codec.H264), 0, 0, 60, 20_000))
        val params = look.hears<VideoParams>("video params") { true }
        check(params == VideoParams(4, Codec.Hevc, 320, 200, 60)) { params }
        await("100 pictures", { "${look.pictures} pictures, ${look.heard}" }) {
            look.pictures.takeIf { it >= 100 }
        }
        val keys = look.keys
        viewer.requestKeyFrame()
        await("a new key frame") { look.keys.takeIf { it > keys } }
        check(look.wrong == null) { "${look.wrong}" }
        val stats = look.hears<Stats>("stats") { it.fps > 10 && it.glassUs > 0 }
        println("        $stats")
        viewer.setAudio(true)
        look.hears<String>("a reason for no sound") { "sound is off on this phone" in it }
        ok("pictures, and a refusal in the backend's own words")
    }

    private fun input(viewer: Viewer) {
        phone.hands.clear()
        viewer.pointerTo(4, 0.25f, 0.5f)
        viewer.button(PointerButton.Left, true)
        viewer.button(PointerButton.Left, false)
        viewer.touch(1, TouchPhase.Down, 4, 0.5f, 0.75f)
        viewer.key(0x28, true)
        viewer.text("سلام 👋")
        viewer.system(SystemKey.Home)
        viewer.releaseAll()
        val expected = listOf(
            "to 4 0.25 0.5", "Left true", "Left false", "finger 1 Down 0.5 0.75", "key 40 true",
            "text سلام 👋", "Home", "release",
        )
        await("input", { phone.hands }) { phone.hands.takeIf { it.containsAll(expected) } }
        check(phone.hands.filter { it in expected } == expected) { "in order: ${phone.hands}" }
        ok("input")
    }

    private fun clipboard() {
        fun goes(from: Device, to: Device, content: ClipboardContent) {
            val copied = await("someone watching the clipboard") { from.copied }
            copied.changed(content)
            await("the copy", { to.copies }) {
                to.copies.firstOrNull {
                    it.text == content.text && it.png.contentEquals(content.png)
                }
            }
        }
        goes(phone, tablet, ClipboardContent("نسخة", "<b>نسخة</b>", null))
        // What claims to be a picture and is none stays out, and what comes after it still arrives.
        val junk = ClipboardContent(null, null, ByteArray(1_000) { it.toByte() })
        checkNotNull(tablet.copied).changed(junk)
        Thread.sleep(300)
        check(phone.copies.isEmpty()) { "a picture that is no PNG was let in" }
        val signature = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
        val png = signature + ByteArray(300_000) { (it * 7).toByte() }
        goes(tablet, phone, ClipboardContent(null, null, png))
        ok("clipboard, both ways, and no picture that isn't one")
    }

    /** Because someone said so, and not because they copied it. It waits until it is there. */
    private fun sentCopy(session: String) {
        val copy = ClipboardContent("a word $session", null, null)
        tablet.node.sendClipboard(phone.node.id, copy)
        check(phone.copies.any { it.text == copy.text }) { "it said so too early: ${phone.copies}" }
        ok("a copy, $session")
    }

    private fun asks(viewer: Viewer, look: Look) {
        viewer.pickFiles()
        phone.hears("filesWanted ${tablet.node.id}")
        viewer.power(PowerAct.Restart)
        look.hears<String>("why a phone doesn't restart") { "put to sleep or started again" in it }
        ok("asking for files, and for what a phone can't do")
    }

    /** Left dark, for the stop key. */
    private fun dark(viewer: Viewer, look: Look) {
        look.hears<String>("that it has a way") { it == "dark false" }
        viewer.setDarkScreen(true)
        look.hears<String>("the dark") { it == "dark true" }
        look.heard.clear()
        viewer.setDarkScreen(false)
        look.hears<String>("the light") { it == "dark false" }
        viewer.setDarkScreen(true)
        look.hears<String>("the dark again") { it == "dark true" }
        val screen = phone.hands.filter { it in listOf("dark", "lit", "locked") }
        check(screen == listOf("dark", "lit", "dark")) { screen }
        ok("a dark screen")
    }

    private fun file() {
        val file = File(files, "صورة 1.bin").apply { writeBytes(ByteArray(3_000_000) { (it * 7).toByte() }) }
        val transfer = tablet.node.sendFiles(phone.node.id, listOf(file.path)).single()
        tablet.hears<TransferStatus>("sent file") { it.id == transfer && it.phase == TransferPhase.Done }
        val saved = phone.hears<TransferStatus>("received file") {
            it.direction == Direction.Receiving && it.phase == TransferPhase.Done
        }
        val there = File(checkNotNull(saved.detail) { "saved nowhere" })
        check(there.parentFile.canonicalFile == phone.downloads.canonicalFile) { there }
        check(there.name == file.name && there.readBytes().contentEquals(file.readBytes()))
        ok("a file")
    }

    /** Nobody may send files now. Gives what was refused. */
    private fun refusedFolder(): Long {
        File(files, "trip/day 1").apply { mkdirs() }.resolve("page.txt").writeText("words")
        phone.node.setRights(tablet.node.id, Rights(true, true, true, false, unattended = true, browse = false))
        phone.heard.clear()
        val refused = tablet.node.sendFiles(phone.node.id, listOf(File(files, "trip").path)).single()
        tablet.hears<TransferStatus>("a no") { it.id == refused && it.phase == TransferPhase.Failed && it.name == "trip/day 1/page.txt" }
        phone.hears("sessionEnded")
        nobodyControls()
        return refused
    }

    private fun folderAgain(refused: Long) {
        phone.node.setRights(tablet.node.id, Rights(true, true, true, true, unattended = true, browse = false))
        val again = tablet.node.sendAgain(refused)
        tablet.hears<TransferStatus>("sent again") { it.id == again && it.phase == TransferPhase.Done }
        check(File(phone.downloads, "trip/day 1/page.txt").readText() == "words")
        ok("a folder, after a no")
    }

    private fun browse() {
        nobodyControls()
        phone.heard.clear()
        val browser = tablet.node.browse(phone.node.id)
        val no = runCatching { browser.list("") }.exceptionOrNull()
        check(no is CoreException) { "it may look without the right: $no" }
        browser.close()
        phone.hears("sessionEnded")
        nobodyControls()
        phone.node.setRights(tablet.node.id, Rights(false, false, false, false, unattended = true, browse = true))
        phone.heard.clear()
        val allowed = tablet.node.browse(phone.node.id)
        val start = allowed.list("")
        check(start.parent == null && start.entries.single().name == "Everything") { start }
        val inside = allowed.list(start.entries.single().path)
        check(inside.entries.map { it.name } == listOf("trip", "صورة 1.bin")) { inside }
        phone.hears("notice tablet is looking")
        tablet.heard.clear()
        check(allowed.fetch(listOf(inside.entries[0].path)) == 1) { "how many come" }
        // What was fetched arrives although nobody looks any more.
        phone.heard.clear()
        allowed.close()
        tablet.hears<TransferStatus>("the fetched file") {
            it.direction == Direction.Receiving && it.phase == TransferPhase.Done
        }
        check(File(tablet.downloads, "trip/day 1/page.txt").readText() == "words")
        check(runCatching { allowed.list("") }.exceptionOrNull() is CoreException) { "a closed one answers" }
        phone.hears("sessionEnded")
        nobodyControls()
        phone.node.setRights(tablet.node.id, Rights(true, true, true, true, unattended = true, browse = false))
        ok("looking through files and fetching some")
    }

    private fun stop(viewer: Viewer, look: Look) {
        viewer.button(PointerButton.Right, true)
        phone.node.stopAll()
        look.hears<String>("the end") { it == "ended Stopped" }
        phone.hears("sessionEnded")
        await("what was open to close", { phone.hands }) { true.takeIf { phone.hands.containsAll(listOf("picture closed", "input closed", "locked")) } }
        check(phone.hands.indexOf("input closed") > phone.hands.indexOf("release"))
        viewer.close()
        viewer.close()
        ok("the stop key")
    }

    /** Until a moment after it was controlled, the phone gives no trust. */
    private fun nobodyControls() = Thread.sleep(3_500)

    private fun approval() {
        phone.node.setRights(tablet.node.id, Rights(true, true, false, false, unattended = false, browse = false))
        for ((yes, end) in listOf(false to "ended NotAllowed", true to null)) {
            phone.heard.clear()
            val look = Look()
            val viewer = tablet.node.connect(phone.node.id, look)
            val question = phone.hears<Long>("question") { true }
            phone.node.answer(question, yes)
            if (end != null) look.hears<String>("a no") { it == end } else look.hears<List<*>>("welcome") { true }
            viewer.close()
        }
        ok("asking first")
    }

    /** The node is asked to end by the very thread that it waits for. */
    private fun closeFromACallback() {
        phone.node.setRights(tablet.node.id, Rights(true, true, true, true, unattended = true, browse = false))
        phone.heard.clear()
        val look = Look(onWelcome = { tablet.node.close() })
        tablet.node.connect(phone.node.id, look)
        look.hears<List<*>>("the callback to go on") { true }
        phone.hears("sessionEnded")
        // It comes back with what it knew.
        tablet = Device(folder, "tablet", 47_812)
        check(tablet.node.devices().single().id == phone.node.id)
        tablet.node.connect(phone.node.id, Look()).close()
        ok("closing from a callback, and starting again")
    }

    /** A phone can't be woken, and hearing of the network again does no harm. */
    private fun network() {
        val refused = runCatching { tablet.node.wake(phone.node.id) }.exceptionOrNull()
        check(refused is CoreException && !tablet.node.devices().single().canWake) { "$refused" }
        tablet.node.networkChanged()
        val look = Look()
        val viewer = tablet.node.connect(phone.node.id, look)
        look.hears<List<*>>("welcome") { true }
        viewer.close()
        ok("waking and another network")
    }

    private fun unpair() {
        phone.node.unpair(tablet.node.id)
        check(phone.node.devices().isEmpty())
        val look = Look()
        val refused = runCatching { tablet.node.connect(phone.node.id, look) }.exceptionOrNull()
        if (refused == null) look.hears<String>("a refusal") { it.startsWith("ended") }
        check(look.heard.none { it is List<*> }) { "an unpaired device was let in" }
        ok("unpairing")
    }
}
