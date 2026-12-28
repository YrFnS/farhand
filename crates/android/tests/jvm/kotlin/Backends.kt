package com.yrfns.farhand.core

import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch

private fun direct(vararg bytes: Int): ByteBuffer =
    ByteBuffer.allocateDirect(bytes.size).apply {
        for (byte in bytes) put(byte.toByte())
        flip()
    }

/** Writes down what it is asked to do. */
private open class Recorder(val said: MutableList<String>) : InputSink {
    override fun pointerTo(screen: Int, x: Float, y: Float) { said += "pointerTo $screen $x $y" }
    override fun pointerBy(dx: Float, dy: Float) { said += "pointerBy $dx $dy" }
    override fun button(button: PointerButton, down: Boolean) { said += "button $button $down" }
    override fun scroll(dx: Float, dy: Float) { said += "scroll $dx $dy" }
    override fun touch(id: Int, phase: TouchPhase, screen: Int, x: Float, y: Float) {
        said += "touch $id $phase $screen $x $y"
    }
    override fun key(usage: Int, down: Boolean) { said += "key $usage $down" }
    override fun text(text: String) { said += "text $text" }
    override fun system(key: SystemKey) { said += "system $key" }
    override fun releaseAll() { said += "releaseAll" }
    override fun close() { said += "close input" }
}

private class Worker : HostBackend {
    val said = mutableListOf<String>()

    override fun screens() = SCREENS

    override fun openVideo(request: VideoRequest): VideoSource {
        said += "openVideo $request"
        return object : VideoSource {
            var turn = 0
            var width = 1080
            override fun params() =
                if (width < 0) throw BackendException(BackendException.Kind.Lost, "gone")
                else VIDEO.copy(width = width)

            override fun next(timeoutUs: Long): EncodedPicture? {
                same(250_000L, timeoutUs)
                val captured = System.nanoTime() - 20_000_000
                fun picture(data: ByteBuffer, key: Boolean) =
                    EncodedPicture(data, key, captured, captured + 5_000_000)
                return when (turn++) {
                    0 -> picture(direct(1, 2, 255), true)
                    // Only what lies between position and limit, and a slice of it.
                    1 -> picture(direct(1, 2, 3, 4, 5).apply { position(1); limit(4) }, false)
                    2 -> picture(
                        direct(1, 2, 3, 4, 5).apply { position(2) }.slice().asReadOnlyBuffer(),
                        false,
                    )
                    3 -> picture(direct(), false)
                    4 -> null
                    5 -> picture(ByteBuffer.wrap(byteArrayOf(1)), false)
                    6 -> throw BackendException(BackendException.Kind.Unsupported, "no encoder")
                    7 -> throw BackendException(BackendException.Kind.NotAllowed, "say yes first")
                    8 -> throw BackendException(BackendException.Kind.Lost, "the screen went off")
                    9 -> throw BackendException(BackendException.Kind.Failed, "شيء 📱")
                    10 -> throw IllegalStateException("codec in the wrong state")
                    else -> { width = -1; throw NullPointerException() }
                }
            }

            override fun requestKeyFrame() { said += "requestKeyFrame" }
            override fun setBitrate(kbps: Int) { said += "setBitrate $kbps" }
            override fun setPaused(paused: Boolean) { said += "setPaused $paused" }
            override fun close() { said += "close video" }
        }
    }

    override fun openAudio() = object : AudioSource {
        var turn = 0
        override fun params() = AUDIO
        override fun next(timeoutUs: Long) =
            if (turn++ == 0) EncodedSound(direct(7, 8), System.nanoTime()) else null
        override fun close() { said += "close audio" }
    }

    override fun openInput() = Recorder(said)

    override fun clipboard() = object : Clipboard {
        val watching = mutableListOf<OnClipboard>()
        override fun watch(onChange: OnClipboard) { watching += onChange }
        override fun set(content: ClipboardContent) {
            said += "set ${content.text} ${content.html} ${content.png?.size}"
            // The first was replaced, so only the second may be heard.
            for (one in watching) one.changed(ClipboardContent("copied", null, byteArrayOf(1)))
            later = watching.last()
        }
        override fun setFiles(paths: Array<String>) { said += "files ${paths.asList()}" }
    }

    override fun places() = listOf(Place(NAME, "/a/صور"))

    private var darkened = 0

    override fun darken() = object : Darkness {
        private val alone = darkened++ == 0
        private val over = CountDownLatch(1)

        override fun hold(): String? {
            if (alone) return "زر الطاقة"
            over.await()
            return null
        }

        override fun light() { said += "light"; over.countDown() }
        override fun close() { said += "close dark"; over.countDown() }
    }

    lateinit var later: OnClipboard
}

private const val PARAMS =
    "VideoParams { screen: ScreenId(4294967295), codec: Hevc, width: 1080, height: 2400, fps: 120 }"

internal fun workingBackend() {
    val worker = Worker()
    val screen = { id: String, primary: Boolean ->
        "Screen { id: ScreenId($id), name: \"هاتف 📱 a\\0b\", width: 2560, height: 1440, " +
            "primary: $primary }"
    }
    fun picture(bytes: String, key: Boolean) =
        "picture $bytes key $key captured 20 ms ago true encoded after 5 ms true"
    val expected = listOf(
        "screens Ok([${screen("0", true)}, ${screen("4294967295", false)}])",
        "video params $PARAMS",
        picture("[1, 2, 255]", true),
        picture("[2, 3, 4]", false),
        picture("[3, 4, 5]", false),
        picture("[]", false),
        "no picture",
        "picture Failed(\"the encoder gave a buffer that can't be read\")",
        "picture Unsupported(\"no encoder\")",
        "picture NotAllowed(\"say yes first\")",
        "picture Lost(\"the screen went off\")",
        "picture Failed(\"شيء 📱\")",
        "picture Failed(\"codec in the wrong state\")",
        "picture Failed(\"the app failed and didn't say why\")",
        // Kotlin can't say any more, so it is the last answer.
        "video params again $PARAMS",
        "audio params AudioParams { sample_rate: 48000, channels: 2, packet_us: 10000 }",
        "sound Some([7, 8])",
        "sound None",
    ) + List(9) { "input Ok(())" } + listOf(
        "watch Ok(())",
        "watch Ok(())",
        "set Ok(())",
        "files Ok(())",
        "set Some(Ok(()))",
    ) + List(2) {
        "second ClipboardContent { text: Some(\"copied\"), html: None, png: Some([1]) }"
    } + "places Ok([Place { name: \"هاتف 📱 a\\0b\", path: \"/a/صور\" }])" + "lit Lost(\"زر الطاقة\")"
    val found = tryBackend(worker).asList()
    same(expected.size, found.size, found)
    expected.zip(found).forEach { (one, other) -> same(one, other) }

    val asked = listOf(
        "openVideo VideoRequest(screen=3, codecs=[Hevc, H264], fitWidth=1280, fitHeight=720, " +
            "maxFps=60, maxKbps=30000)",
        "requestKeyFrame", "setBitrate 5000", "setPaused true", "setPaused false", "close video",
        "close audio",
        "pointerTo -1 0.25 1.0", "pointerBy -3.5 4.0", "button Forward true", "scroll 0.0 -1.0",
        "touch 255 Cancel 1 0.5 0.75", "key 40 false", "text $NAME", "system SecureAttention",
        "releaseAll", "releaseAll", "close input",
        "set $NAME <b>x</b> 256", "files [/a/صورة.jpg, /a/b]", "set $NAME <b>x</b> 256",
        "close dark", "light", "close dark", "close dark",
    )
    asked.zip(worker.said).forEach { (one, other) -> same(one, other) }
    same(asked.size, worker.said.size)
    // The core has let go of the clipboard. Android hasn't.
    worker.later.changed(ClipboardContent("nobody hears this", null, null))
}

internal fun throwingBackend() {
    fun no(kind: BackendException.Kind): Nothing = throw BackendException(kind, "no $kind")
    val said = tryBackend(object : HostBackend {
        override fun screens(): List<Screen> = no(BackendException.Kind.Unsupported)
        override fun openVideo(request: VideoRequest) = no(BackendException.Kind.NotAllowed)
        override fun openAudio() = no(BackendException.Kind.Lost)
        override fun openInput() = no(BackendException.Kind.Failed)
        override fun clipboard(): Clipboard = throw StackOverflowError("deep")
        override fun places(): List<Place> = no(BackendException.Kind.NotAllowed)
        override fun darken() = no(BackendException.Kind.Unsupported)
    })
    same(
        listOf(
            "screens Err(Unsupported(\"no Unsupported\"))",
            "open_video NotAllowed(\"no NotAllowed\")",
            "open_audio Lost(\"no Lost\")",
            "open_input Failed(\"no Failed\")",
            "no clipboard",
            "places Err(NotAllowed(\"no NotAllowed\"))",
            "darken Unsupported(\"no Unsupported\")",
        ),
        said.asList(),
    )

    // Opened, but useless: it has to be closed again. And a hand that fails
    // while it lets go.
    val closed = mutableListOf<String>()
    val half = tryBackend(object : HostBackend {
        override fun screens() = emptyList<Screen>()
        override fun openVideo(request: VideoRequest) = object : VideoSource {
            override fun params() = VIDEO.copy(fps = -1)
            override fun next(timeoutUs: Long) = null
            override fun requestKeyFrame() = Unit
            override fun setBitrate(kbps: Int) = Unit
            override fun setPaused(paused: Boolean) = Unit
            override fun close() { closed += "video"; error("can't close") }
        }
        override fun openAudio() = object : AudioSource {
            override fun params(): AudioParams = no(BackendException.Kind.Unsupported)
            override fun next(timeoutUs: Long) = null
            override fun close() { closed += "audio" }
        }
        override fun openInput() = object : Recorder(mutableListOf()) {
            override fun releaseAll() = no(BackendException.Kind.Lost)
            override fun close() { closed += "input" }
        }
        override fun clipboard() = null
        override fun places() = emptyList<Place>()
        override fun darken() = no(BackendException.Kind.Lost)
    })
    same(
        listOf(
            "screens Ok([])",
            "open_video Failed(\"-1 can't be a number of frames a second\")",
            "open_audio Unsupported(\"no Unsupported\")",
        ) + List(8) { "input Ok(())" } + listOf("input Err(Lost(\"no Lost\"))", "no clipboard", "places Ok([])", "darken Lost(\"no Lost\")"),
        half.asList(),
    )
    same(listOf("video", "audio", "input"), closed)
}
