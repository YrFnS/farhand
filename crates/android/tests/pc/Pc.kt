package com.yrfns.farhand.core

import com.yrfns.farhand.input.DirectReader
import com.yrfns.farhand.input.Finger
import com.yrfns.farhand.input.GestureSizes
import com.yrfns.farhand.input.Hands
import com.yrfns.farhand.input.Modifier
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.input.Touches
import com.yrfns.farhand.input.Typing
import com.yrfns.farhand.input.TypingTarget
import com.yrfns.farhand.viewer.ViewTransform
import com.yrfns.farhand.viewer.parameterSets
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.system.exitProcess

/**
 * The phone's looking side against the real PC app, on a desktop that nobody sees: the core over
 * JNI and the app's own gestures, typing and picture reading. `wev` says what arrives over there.
 * Android's screen, decoder and keyboard are the only parts that are missing. Run it with
 * `tests/run.sh pc`.
 */
fun main(args: Array<String>) {
    val pc = Pc(farhand = args[0], folder = File(args[1]))
    try {
        pc.run()
        println("the phone's side and the PC app get along")
    } catch (error: Throwable) {
        println("FAILED")
        error.printStackTrace(System.out)
        pc.close()
        exitProcess(1)
    }
    pc.close()
    exitProcess(0)
}

private const val PATIENCE_MS = 40_000L

private fun <T : Any> await(what: String, seen: () -> Any = { "" }, find: () -> T?): T {
    val end = System.currentTimeMillis() + PATIENCE_MS
    while (System.currentTimeMillis() < end) {
        find()?.let { return it }
        Thread.sleep(10)
    }
    throw AssertionError("no $what. There was: ${seen()}")
}

private fun ok(what: String) = println("ok      $what")

private fun output(vararg command: String): String {
    val process = ProcessBuilder(*command).redirectErrorStream(true).start()
    val text = process.inputStream.bufferedReader().readText()
    check(process.waitFor(30, TimeUnit.SECONDS)) { "${command[0]} doesn't end" }
    return text.trim()
}

/** A device whose own screen nobody asks for. */
private class Device(dataDir: File, name: String, port: Int, val downloads: File) : HostBackend, NodeEvents {
    val heard = CopyOnWriteArrayList<Any>()
    val copies = CopyOnWriteArrayList<ClipboardContent>()

    @Volatile var copied: OnClipboard? = null

    val node = Node.start(
        this, dataDir.path, "0.1.0",
        Node.defaultSettings().copy(
            deviceName = name, port = port, discoverable = false, downloadDir = downloads.apply { mkdirs() }.path,
        ),
        this, this,
    )

    override fun screens() = emptyList<Screen>()
    override fun openVideo(request: VideoRequest): VideoSource = throw no()
    override fun openInput(): InputSink = throw no()
    override fun openAudio(): AudioSource = throw no()
    override fun places() = emptyList<Place>()
    override fun darken(): Darkness = throw BackendException(BackendException.Kind.Unsupported, "not here")
    private fun no() = BackendException(BackendException.Kind.Unsupported, "not in this test")
    override fun clipboard() = object : Clipboard {
        override fun watch(onChange: OnClipboard) { copied = onChange }
        override fun set(content: ClipboardContent) { copies += content }
        override fun setFiles(paths: Array<String>) = Unit
    }

    override fun approval(id: Long, device: String, name: String) = Unit
    override fun approvalOver(id: Long) = Unit
    override fun paired(device: PairedDevice) { heard += device }
    override fun pairingFailed(reason: String) { heard += "pairingFailed $reason" }
    override fun pairingClosed() = Unit
    override fun devicesChanged() = Unit
    override fun nearbyChanged() = Unit
    override fun sessionStarted(session: SessionStatus) = Unit
    override fun sessionEnded(id: Long, reason: EndReason) = Unit
    override fun transfer(status: TransferStatus) { heard += status }
    override fun filesWanted(device: String) { heard += "filesWanted $device" }
    override fun notice(text: String) { heard += "notice $text" }
}

/** Stands where the decoder would, and keeps the pictures for a real one. */
private class Look : ViewerEvents {
    val heard = CopyOnWriteArrayList<Any>()

    @Volatile var viewer: Viewer? = null
    @Volatile var wrong: String? = null
    @Volatile var pictures = 0
    @Volatile var stream: File? = null
    private var params: VideoParams? = null

    inline fun <reified T : Any> hears(what: String, crossinline which: (T) -> Boolean = { true }): T =
        await(what, { heard }) { heard.filterIsInstance<T>().firstOrNull { which(it) } }

    override fun welcome(info: DeviceInfo, rights: Rights, screens: List<Screen>) {
        heard += info
        heard += rights
        heard.addAll(screens)
    }
    override fun video(params: VideoParams) {
        this.params = params
        pictures = 0
        heard += params
    }
    override fun picture(seq: Long, key: Boolean, data: ByteBuffer) {
        val sets = parameterSets(checkNotNull(params).codec, data)
        if (key && sets == null) wrong = "key frame $seq has no parameter sets, so no decoder could start with it"
        if (pictures == 0 && !key) wrong = "the first picture isn't a key frame"
        val bytes = ByteArray(data.remaining()).also { data.duplicate().get(it) }
        stream?.appendBytes(bytes)
        pictures++
        viewer?.shown(seq)
    }
    override fun screens(screens: List<Screen>) = Unit
    override fun rights(rights: Rights) = Unit
    override fun videoStopped(reason: String) { heard += "videoStopped $reason" }
    override fun audio(params: AudioParams) { heard += params }
    override fun audioPacket(data: ByteBuffer) = Unit
    override fun audioStopped(reason: String) { heard += "audioStopped $reason" }
    override fun stats(stats: Stats) { heard += stats }
    override fun pointer(look: PointerLook) { heard += look }
    override fun pointerPicture(width: Int, height: Int, hotX: Int, hotY: Int, scale: Int, data: ByteBuffer) = Unit
    override fun ownScreen(screen: Int) { heard += "own screen $screen" }
    override fun darkScreen(on: Boolean) { heard += "dark $on" }
    override fun refused(reason: String) { heard += "refused $reason" }
    override fun ended(reason: EndReason) { heard += "ended $reason" }
}

private class Pc(private val farhand: String, private val folder: File) {
    private val started = mutableListOf<Process>()
    private val desk = File(folder, "desk downloads")
    private lateinit var phone: Device
    private lateinit var deskId: String

    /** What `wev` got, a line each. */
    private val seen = CopyOnWriteArrayList<String>()

    fun close() = started.reversed().forEach {
        it.destroy()
        it.waitFor(5, TimeUnit.SECONDS)
    }

    fun run() {
        pair()
        started += ProcessBuilder(farhand, "--background").inheritIO().start()
        await("a PC app that answers") { true.takeIf { "isn't running" !in output(farhand, "status") } }
        ticking()
        watching()
        val look = Look()
        val viewer = phone.node.connect(deskId, look)
        look.viewer = viewer
        val info = look.hears<DeviceInfo>("welcome")
        check(info.name == "desk" && info.platform == Platform.Linux) { info }
        val screen = look.hears<Screen>("a screen")
        ok("a session with $info and $screen")
        for (codecs in listOf(listOf(Codec.Hevc), listOf(Codec.Hevc, Codec.H264))) pictures(viewer, look, screen, codecs)
        fingers(viewer, screen, look.heard.filterIsInstance<VideoParams>().last())
        typing(viewer)
        clipboard()
        files()
        viewer.setAudio(true)
        look.hears<Any>("sound, or why there is none") { it is AudioParams || "$it".startsWith("audioStopped") }
        println("        ${look.heard.last()}")
        output(farhand, "stop")
        look.hears<String>("the end") { it == "ended Stopped" }
        ok("the PC's stop")
    }

    private fun pair() {
        val pc = Device(File(System.getenv("XDG_DATA_HOME"), "farhand"), "desk", 47_821, desk)
        phone = Device(File(folder, "phone"), "phone", 47_822, File(folder, "phone downloads"))
        deskId = pc.node.id
        phone.node.pairWithLink(pc.node.openPairing().link)
        for (device in listOf(phone, pc)) {
            await("pairing", { device.heard }) { device.heard.filterIsInstance<PairedDevice>().firstOrNull() }
        }
        pc.node.close()
        ok("pairing, with the PC app's own folder")
    }

    /** Something that moves, in a corner. */
    private fun ticking() {
        started += ProcessBuilder("foot", "-a", "ticks", "sh", "-c", "while :; do date +%N; sleep 0.02; done")
            .redirectErrorStream(true).redirectOutput(File(folder, "foot.log")).start()
    }

    private fun watching() {
        val wev = ProcessBuilder("stdbuf", "-oL", "wev").redirectErrorStream(true).start()
        started += wev
        val log = File(folder, "wev.log")
        Thread { wev.inputStream.bufferedReader().forEachLine { log.appendText("$it\n"); seen += it.trim() } }.apply { isDaemon = true }.start()
        await("a window") { true.takeIf { "\"wev\"" in output("swaymsg", "-t", "get_tree") } }
        output("swaymsg", "[app_id=wev] focus")
    }

    private fun pictures(viewer: Viewer, look: Look, screen: Screen, codecs: List<Codec>) {
        look.heard.clear()
        val stream = File(folder, "${codecs.joinToString("+")}.stream")
        look.stream = stream
        viewer.startVideo(VideoRequest(screen.id, codecs, 2400, 1080, 60, 20_000))
        val params = look.hears<VideoParams>("video params")
        // Few, because a debug build without a graphics card is slow.
        val wanted = 8
        await("$wanted pictures", { "${look.pictures} pictures, ${look.heard}" }) { true.takeIf { look.pictures >= wanted } }
        viewer.requestKeyFrame()
        val stats = look.hears<Stats>("stats") { it.fps > 0 }
        viewer.stopVideo()
        Thread.sleep(500)
        look.stream = null
        check(look.wrong == null) { "${look.wrong}" }
        val format = if (params.codec == Codec.Hevc) "hevc" else "h264"
        val read = output(
            "ffprobe", "-v", "error", "-f", format, "-count_frames", "-of", "default=nk=0:nw=1", "-show_entries",
            "stream=codec_name,width,height,has_b_frames,nb_read_frames,color_range,color_space", stream.path,
        ).lines()
        for (line in listOf("codec_name=$format", "width=${params.width}", "height=${params.height}")) {
            check(line in read) { "$line isn't in $read" }
        }
        // A decoder that expects pictures out of order would hold each one back.
        check("has_b_frames=0" in read) { "the pictures may be out of order: $read" }
        check("nb_read_frames=${look.pictures}" in read) { "${look.pictures} pictures came, but $read" }
        println("        $params ${read.drop(3)}\n        $stats")
        ok("$format that a decoder takes from its first picture on")
    }

    /** A place on the desk, as `wev` last said it. */
    private fun pointer(): Pair<Float, Float>? = seen.lastOrNull { "wl_pointer" in it && "x, y: " in it }
        ?.substringAfterLast("x, y: ")?.split(", ")?.let { (x, y) -> x.toFloat() to y.toFloat() }

    private fun landed(x: Float, y: Float) = await("pointer at $x, $y", { "${pointer()} ${seen.takeLast(12)}" }) {
        pointer()?.takeIf { abs(it.first - x) <= 1.5f && abs(it.second - y) <= 1.5f }
    }

    private fun arrives(what: String, from: Int = 0) =
        await(what, { seen.takeLast(8) }) { seen.drop(from).firstOrNull { what in it } }

    private fun fingers(viewer: Viewer, screen: Screen, params: VideoParams) {
        // A phone held sideways, with the picture that came.
        val view = ViewTransform().apply { room(2400f, 1080f); picture(params.width, params.height) }
        val reader = DirectReader(GestureSizes(2.75f), PcHands(viewer, screen, view))
        fun at(x: Float, y: Float) = Finger(
            0, view.left + x / screen.width * view.shownWidth, view.top + y / screen.height * view.shownHeight,
        )
        fun touch(phase: TouchPhase, time: Long, vararg fingers: Finger) =
            reader.touch(Touches(phase, time, fingers.last().id, fingers.toList()))
        fun tap(x: Float, y: Float, time: Long) {
            val before = seen.size
            touch(TouchPhase.Down, time, at(x, y))
            touch(TouchPhase.Up, time + 60, at(x, y))
            landed(x, y)
            arrives("(left), state: 1 (pressed)", before)
            arrives("(left), state: 0 (released)", before)
        }
        tap(1_200f, 700f, 1_000)
        tap(1_900f, 1_070f, 3_000)
        view.zoomBy(3f, 700f, 500f)
        tap(900f, 480f, 5_000)
        ok("taps land where the finger was, zoomed in too")
        val before = seen.size
        touch(TouchPhase.Down, 7_000, at(1_000f, 500f))
        reader.timeUp(7_000 + 500)
        touch(TouchPhase.Up, 7_600, at(1_000f, 500f))
        arrives("(right), state: 0 (released)", before)
        landed(1_000f, 500f)
        ok("a long press is the right button")
        // Not in the middle, where the PC app's own notice is: it shows that the PC is controlled.
        val low = at(1_000f, 800f)
        fun two(up: Float) = arrayOf(Finger(0, low.x, low.y - up), Finger(1, low.x + 200, low.y - up))
        touch(TouchPhase.Down, 9_000, two(0f)[0])
        touch(TouchPhase.Down, 9_020, *two(0f))
        for (step in 1..6) touch(TouchPhase.Move, 9_020L + step * 10, *two(step * 40f))
        touch(TouchPhase.Up, 9_200, *two(240f))
        touch(TouchPhase.Up, 9_210, two(240f)[0])
        // Fingers that go up push the page up, which is the wheel turned down.
        val wheel = arrives("(vertical), value: ", before)
        check(wheel.substringAfter("value: ").trim().toFloat() > 0) { "turned the wrong way: $wheel" }
        ok("two fingers turn the wheel")
    }

    /** The keys pressed since then, each as the line that says what it is. */
    private fun pressed(from: Int): List<String> {
        val lines = seen.drop(from)
        val keys = lines.indices.filter { "wl_keyboard] key: " in lines[it] && "(pressed)" in lines[it] }
        // `wev` listens once for each time that the desktop got a new device.
        val first = keys.firstOrNull()?.let { lines[it].substringBefore(":") }
        return keys.filter { lines[it].startsWith("$first:") }.mapNotNull { lines.getOrNull(it + 1) }
    }

    private fun typing(viewer: Viewer) {
        val sticky = StickyKeys { usage, down -> viewer.key(usage, down) }
        val target = object : TypingTarget {
            override fun text(text: String) = viewer.text(text)
            override fun key(usage: Int) = sticky.press(usage)
            override val modified get() = sticky.active
        }
        fun typed(expected: String, act: Typing.() -> Unit) {
            val from = seen.size
            Typing(target).act()
            fun letters() = pressed(from).map { it.substringAfter("utf8: '").substringBeforeLast("'") }
            await("\"$expected\" typed", { pressed(from) }) { true.takeIf { letters().joinToString("") == expected } }
        }
        typed("سلام عليكم") { compose("سل"); compose("سلام"); commit("سلام"); commit(" "); compose("عليكم"); finish() }
        typed("Hé €20 ñ") { commit("Hé €20 ñ") }
        val before = seen.size
        Typing(target).apply { commit("teh"); recompose(0, 3); commit("the") }
        await("two backspaces", { pressed(before) }) {
            true.takeIf { pressed(before).count { "BackSpace" in it } == 2 && pressed(before).size == 7 }
        }
        val shortcut = seen.size
        sticky.tap(Modifier.Ctrl, 0)
        Typing(target).commit("c")
        arrives("Control_L", shortcut)
        // Ctrl makes this out of a C.
        arrives("sym: c", shortcut)
        ok("typing, in Arabic, with accents, with corrections and with Ctrl")
    }

    private fun clipboard() {
        val copied = await("someone watching the phone's clipboard") { phone.copied }
        copied.changed(ClipboardContent("من الهاتف 1", "<b>من الهاتف 1</b>", null))
        await("the phone's copy on the PC", { output("wl-paste", "-n") }) {
            true.takeIf { output("wl-paste", "-n") == "من الهاتف 1" }
        }
        val copy = ProcessBuilder("wl-copy").redirectErrorStream(true).redirectOutput(File(folder, "copy.log")).start()
        copy.outputStream.use { it.write("من الحاسوب 2".toByteArray()) }
        await("the PC's copy on the phone", { phone.copies }) { phone.copies.firstOrNull { it.text == "من الحاسوب 2" } }
        ok("clipboard, both ways")
    }

    private fun files() {
        val sent = File(folder, "صورة 1.bin").apply { writeBytes(ByteArray(2_000_000) { (it * 7).toByte() }) }
        phone.node.sendFiles(deskId, listOf(sent.path))
        val there = File(desk, sent.name)
        await("the file on the PC", { "${desk.list()?.toList()} ${phone.heard}" }) {
            true.takeIf { there.exists() && there.readBytes().contentEquals(sent.readBytes()) }
        }
        val back = File(folder, "from the PC.txt").apply { writeText("مرحبا") }
        println("        ${output(farhand, "send", "phone", back.path)}")
        val saved = await("the PC's file on the phone", { phone.heard }) {
            phone.heard.filterIsInstance<TransferStatus>()
                .firstOrNull { it.direction == Direction.Receiving && it.phase == TransferPhase.Done }
        }
        check(File(checkNotNull(saved.detail)).readText() == "مرحبا")
        ok("files, both ways")
    }
}

/** `RemoteHands` without Android's views. */
private class PcHands(val viewer: Viewer, val screen: Screen, val view: ViewTransform) : Hands {
    override fun pointerTo(x: Float, y: Float) = view.spot(x, y).let { viewer.pointerTo(screen.id, it.x, it.y) }
    override fun pointerBy(dx: Float, dy: Float) = viewer.pointerBy(dx, dy)
    override fun button(button: PointerButton, down: Boolean) = viewer.button(button, down)
    override fun scroll(dx: Float, dy: Float) = viewer.scroll(dx, dy)
    override fun touch(id: Int, phase: TouchPhase, x: Float, y: Float) = Unit
    override fun switchScreen(step: Int) = Unit
    override fun holds(x: Float, y: Float) = view.holds(x, y, 40f)
    override val zoomed get() = view.zoomed
    override fun zoom(factor: Float, x: Float, y: Float) = view.zoomBy(factor, x, y)
    override fun pan(dx: Float, dy: Float) = view.panBy(dx, dy)
    override fun resetView() = view.reset()
    override fun feel() = Unit
}
