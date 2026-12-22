package com.yrfns.farhand.checks.host

import com.yrfns.farhand.core.AudioParams
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.EncodedPicture
import com.yrfns.farhand.core.EncodedSound
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource
import com.yrfns.farhand.helper.Channel
import com.yrfns.farhand.helper.Handshake
import com.yrfns.farhand.helper.HelperHand
import com.yrfns.farhand.helper.Kind
import com.yrfns.farhand.helper.MediaServer
import com.yrfns.farhand.helper.RemoteAudio
import com.yrfns.farhand.helper.RemoteVideo
import com.yrfns.farhand.helper.Wire
import com.yrfns.farhand.helper.readText
import com.yrfns.farhand.helper.writeText
import java.io.DataOutputStream
import java.io.IOException
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.random.Random

// What the app and the helper say to each other, with made-up pictures and sound.

fun main() {
    messages()
    video()
    sound()
    hand()
}

private fun pair(): Pair<Wire, Socket> = ServerSocket(0, 1, here).use { server ->
    val one = Socket(here, server.localPort)
    Wire(server.accept()) to one
}

private fun messages() {
    check("texts of every kind come through") {
        val (wire, socket) = pair()
        val other = Wire(socket)
        val texts = listOf("", "abc", "مرحبا", "😀".repeat(20_000), null)
        wire.send(Kind.Clip) { texts.forEach { writeText(it) } }
        val reader = other.receive().reader()
        same(texts.map { reader.readText() }, texts)
        other.close()
        refuses<IOException> { while (true) wire.receive() }
    }
    check("a message that says it is too long is refused before it is read") {
        for (length in listOf(-1, Kind.Key.limit + 1, Int.MAX_VALUE, Int.MIN_VALUE)) {
            val (wire, socket) = pair()
            DataOutputStream(socket.getOutputStream()).run {
                writeByte(Kind.Key.ordinal)
                writeInt(length)
            }
            same(refuses<IOException> { wire.receive() }.message, "a Key message is too long")
            socket.close()
        }
    }
    check("an unknown kind, a cut message and a text that lies about its length") {
        val (wire, socket) = pair()
        socket.getOutputStream().write(200)
        same(refuses<IOException> { wire.receive() }.message, "an unknown kind of message")
        val (second, cut) = pair()
        cut.getOutputStream().write(byteArrayOf(Kind.Key.ordinal.toByte(), 0, 0, 0, 5, 1, 2))
        cut.close()
        refuses<IOException> { second.receive() }
        val (third, liar) = pair()
        Wire(liar).send(Kind.Text) { writeInt(1_000_000_000); writeInt(7) }
        refuses<IOException> { third.receive().reader().readText() }
    }
    check("nothing too long is ever sent") {
        val (wire, _) = pair()
        refuses<IOException> { wire.send(Kind.Text) { writeText("x".repeat(70_000)) } }
    }
    check("hostile rubbish after the handshake ends the connection and not the helper") {
        val random = Random(11)
        val phone = Phone { channel, wire ->
            if (channel == Channel.Video) MediaServer.video(wire) { FakeScreen(it) } else MediaServer.audio(wire) { FakeSound() }
        }
        phone.use {
            repeat(200) {
                val socket = phone.raw()
                Handshake.ask(socket, token, if (random.nextBoolean()) Channel.Video else Channel.Audio)
                try {
                    socket.getOutputStream().write(random.nextBytes(random.nextInt(1, 400)).also { it[0] = random.nextInt(24).toByte() })
                    if (random.nextBoolean()) socket.getOutputStream().write(byteArrayOf(Kind.Open.ordinal.toByte(), 0, 0, 0, 64) + random.nextBytes(64))
                } catch (_: IOException) {
                    // Dropped already.
                }
                socket.close()
            }
            // Places are given back, and the next one is served.
            RemoteVideo(phone.dial(Channel.Video), REQUEST).use { same(it.next(0)?.key, true) }
        }
    }
}

private val REQUEST = VideoRequest(0, listOf(Codec.Hevc, Codec.H264), 1280, 720, 60, 12_000)

private class FakeScreen(val request: VideoRequest) : VideoSource {
    var made = 0
    var kbps = 0
    private var still = false
    var key = true
    var closed = false
    val data: ByteBuffer = ByteBuffer.allocateDirect(PICTURE)

    /** It turns before the fifth picture. */
    override fun params() = VideoParams(request.screen, Codec.Hevc, if (made < 5) 720 else 1600, kbps, request.maxFps)

    override fun next(timeoutUs: Long): EncodedPicture? {
        if (still) return null
        if (made == LAST) throw BackendException(BackendException.Kind.NotAllowed, "the owner said stop")
        made++
        data.clear()
        data.putInt(0, made).limit(if (made % 2 == 0) PICTURE else 1_000)
        return EncodedPicture(data, key, made * 10L, made * 10L + 1).also { key = false }
    }

    override fun requestKeyFrame() { key = true }
    override fun setBitrate(kbps: Int) { this.kbps = kbps }
    override fun setPaused(paused: Boolean) { still = paused }
    override fun close() { closed = true }

    companion object {
        const val PICTURE = 400_000
        const val LAST = 2_000
    }
}

private class FakeSound : AudioSource {
    private var made = 0
    override fun params() = AudioParams(48_000, 2, 20_000)
    override fun next(timeoutUs: Long): EncodedSound? =
        if (++made % 2 == 0) null else EncodedSound(ByteBuffer.allocateDirect(200).put(0, made.toByte()), made.toLong())
    override fun close() = Unit
}

private fun video() {
    val screens = LinkedBlockingQueue<FakeScreen>()
    val phone = Phone { _, wire -> MediaServer.video(wire) { FakeScreen(it).also(screens::add) } }
    check("pictures come through whole, one for each question") {
        val source = RemoteVideo(phone.dial(Channel.Video), REQUEST)
        val screen = screens.take()
        same(screen.request, REQUEST)
        val first = checkNotNull(source.next(1_000))
        same(listOf(first.key, first.capturedNanos, first.encodedNanos, first.data.getInt(0)), listOf(true, 10L, 11L, 1))
        same(first.data.isDirect to first.data.remaining(), true to 1_000)
        same(source.next(0)?.data?.remaining(), FakeScreen.PICTURE)
        source.requestKeyFrame()
        source.setBitrate(777)
        same(source.next(0)?.key, true)
        same(source.params().height, 777)
        source.setPaused(true)
        same(source.next(0), null)
        source.setPaused(false)
        same(source.next(0)?.key to source.params().width, false to 720)
        // The phone turned: the new size is there with the picture it is about.
        same(source.next(0)?.data?.getInt(0) to source.params().width, 5 to 1600)
        val began = System.nanoTime()
        repeat(FakeScreen.LAST - 5) { checkNotNull(source.next(0)) }
        val each = (System.nanoTime() - began) / (FakeScreen.LAST - 5) / 1_000
        println("   one 200 kB picture on average takes $each us from the helper to the app")
        val end = refuses<BackendException> { source.next(0) }
        same(end.kind to end.message, BackendException.Kind.NotAllowed to "the owner said stop")
        source.close()
        repeat(50) { if (!screen.closed) Thread.sleep(20) }
        same(screen.closed, true)
    }
    check("a helper that refuses says why, and one that dies is Lost") {
        val refusing = Phone { _, wire ->
            MediaServer.video(wire) { throw BackendException(BackendException.Kind.Unsupported, "no encoder") }
        }
        val no = refuses<BackendException> { RemoteVideo(refusing.dial(Channel.Video), REQUEST) }
        same(no.kind to no.message, BackendException.Kind.Unsupported to "no encoder")
        val dying = Phone { _, wire -> wire.receive() }
        same(refuses<BackendException> { RemoteVideo(dying.dial(Channel.Video), REQUEST) }.kind, BackendException.Kind.Lost)
        val broken = Phone { _, wire -> MediaServer.video(wire) { error("secret words") } }
        val why = refuses<BackendException> { RemoteVideo(broken.dial(Channel.Video), REQUEST) }
        same(why.kind, BackendException.Kind.Failed)
        check("IllegalStateException in" in why.message.orEmpty() && "secret" !in why.message.orEmpty()) { "$why" }
        same(broken.said.poll(5, TimeUnit.SECONDS), "a connection failed: java.lang.IllegalStateException")
    }
    phone.close()
}

private fun sound() {
    check("sound comes through, and silence as nothing") {
        Phone { _, wire -> MediaServer.audio(wire) { FakeSound() } }.use { phone ->
            RemoteAudio(phone.dial(Channel.Audio)).use { source ->
                same(source.params(), AudioParams(48_000, 2, 20_000))
                val first = checkNotNull(source.next(0))
                same(Triple(first.capturedNanos, first.data.remaining(), first.data.get(0).toInt()), Triple(1L, 200, 1))
                same(source.next(0), null)
                same(source.next(0)?.capturedNanos, 3L)
            }
        }
    }
}

private fun hand() {
    check("everything a hand does fits its message, and long text arrives whole") {
        val (wire, socket) = pair()
        val other = Wire(socket)
        val hand = HelperHand(wire)
        val long = "ab😀".repeat(20_001)
        val sent = Thread {
            hand.finger(255, TouchPhase.Down, 0.5f, 0.25f)
            hand.hover(0f, 1f)
            hand.middle(true, 0f, 1f)
            hand.wheel(0f, 1f, 2f, 3f)
            hand.forward(true)
            hand.key(0x04, true)
            hand.system(SystemKey.Lock)
            hand.release()
            hand.text(long)
            hand.close()
        }.apply { start() }
        other.receive().run {
            same(kind, Kind.Finger)
            reader().run { same(listOf(readShort().toInt(), readByte().toInt(), readFloat(), readFloat()), listOf(255, 0, 0.5f, 0.25f)) }
        }
        same(
            List(7) { other.receive().kind },
            listOf(Kind.Hover, Kind.Middle, Kind.Wheel, Kind.Key, Kind.Key, Kind.System, Kind.Release),
        )
        val got = StringBuilder()
        try {
            while (true) got.append(other.receive().reader().readText())
        } catch (_: IOException) {
            // The hand let go.
        }
        sent.join()
        same(got.toString() == long, true)
        refuses<BackendException> { repeat(3) { hand.key(1, true); Thread.sleep(50) } }
    }
}
