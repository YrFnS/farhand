package com.yrfns.farhand.helper

import com.yrfns.farhand.core.AudioParams
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.EncodedPicture
import com.yrfns.farhand.core.EncodedSound
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource
import com.yrfns.farhand.host.HostReport
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.nio.ByteBuffer

// The screen and the sound over a connection to the helper. One question gets
// one answer, so no picture ever waits in between.

/** The helper's side: answers until the app closes the connection. */
internal object MediaServer {
    fun video(wire: Wire, open: (VideoRequest) -> VideoSource) = guarded(wire) {
        val request = wire.receive().expect(Kind.Open).reader().readRequest()
        open(request).use { source ->
            var told = source.params()
            wire.send(Kind.Params) { writeParams(told) }
            var bytes = ByteArray(0)
            while (true) {
                val message = wire.receive()
                when (message.kind) {
                    Kind.KeyFrame -> source.requestKeyFrame()
                    Kind.Bitrate -> source.setBitrate(message.reader().readInt())
                    Kind.Pause -> source.setPaused(message.reader().readBoolean())
                    Kind.Next -> {
                        val picture = source.next(message.reader().readLong())
                        val now = source.params()
                        if (now != told) wire.send(Kind.Params) { writeParams(now) }
                        told = now
                        if (picture == null) {
                            wire.send(Kind.Nothing)
                        } else {
                            val length = PICTURE_HEADER + picture.data.remaining()
                            if (bytes.size < length) bytes = ByteArray(length * 3 / 2)
                            ByteBuffer.wrap(bytes)
                                .put(if (picture.key) 1 else 0)
                                .putLong(picture.capturedNanos)
                                .putLong(picture.encodedNanos)
                                .put(picture.data.duplicate())
                            wire.send(Kind.Picture, bytes, length)
                        }
                    }
                    else -> throw IOException("a ${message.kind.name} message on the video channel")
                }
            }
        }
    }

    fun audio(wire: Wire, open: () -> AudioSource) = guarded(wire) {
        wire.receive().expect(Kind.Open)
        open().use { source ->
            val params = source.params()
            wire.send(Kind.Params) {
                writeInt(params.sampleRate)
                writeInt(params.channels)
                writeInt(params.packetUs)
            }
            while (true) {
                val sound = source.next(wire.receive().expect(Kind.Next).reader().readLong())
                if (sound == null) {
                    wire.send(Kind.Nothing)
                } else {
                    val bytes = ByteArray(sound.data.remaining()).also(sound.data.duplicate()::get)
                    wire.send(Kind.Sound) {
                        writeLong(sound.capturedNanos)
                        write(bytes)
                    }
                }
            }
        }
    }

    /** Runs [work], and tells the app in words when the phone won't do it. */
    fun guarded(wire: Wire, work: () -> Unit) {
        try {
            work()
        } catch (e: BackendException) {
            refuse(wire, e.kind, e.message)
        } catch (e: RuntimeException) {
            refuse(wire, BackendException.Kind.Failed, broke(e))
            throw e
        } catch (e: LinkageError) {
            refuse(wire, BackendException.Kind.Failed, broke(e))
            throw e
        }
    }

    /** Without the error's own message, which could hold what was typed. */
    private fun broke(e: Throwable) = "farhand's helper failed on this phone (${HostReport.describe(e)})."

    private fun refuse(wire: Wire, kind: BackendException.Kind, why: String?) = wire.send(Kind.Refused) {
        writeByte(kind.ordinal)
        writeText(why?.take(1_000))
    }
}

internal const val PICTURE_HEADER = 1 + 8 + 8

/** An encoder can take a while to start, and to start again after the phone turned. */
private const val OPEN_MILLIS = 8_000

private fun patience(timeoutUs: Long): Int = (timeoutUs / 1_000).coerceIn(0, 60_000).toInt() + OPEN_MILLIS

/** The app's side of the helper's screen. All calls come on one thread. */
internal class RemoteVideo(private val wire: Wire, request: VideoRequest) : VideoSource {
    private var params: VideoParams
    private var data = ByteBuffer.allocateDirect(256 * 1024)

    init {
        params = lostOnError {
            wire.patienceMillis = OPEN_MILLIS
            wire.send(Kind.Open) { writeRequest(request) }
            wire.receive().expect(Kind.Params).reader().readParams()
        }
    }

    override fun params(): VideoParams = params

    override fun next(timeoutUs: Long): EncodedPicture? = lostOnError {
        wire.patienceMillis = patience(timeoutUs)
        wire.send(Kind.Next) { writeLong(timeoutUs) }
        var message = wire.receive()
        if (message.kind == Kind.Params) {
            params = message.reader().readParams()
            message = wire.receive()
        }
        if (message.kind == Kind.Nothing) return@lostOnError null
        message.expect(Kind.Picture)
        if (message.length < PICTURE_HEADER) throw IOException("a picture without its header")
        val header = ByteBuffer.wrap(message.body, 0, PICTURE_HEADER)
        val key = header.get().toInt() != 0
        val captured = header.long
        val encoded = header.long
        val length = message.length - PICTURE_HEADER
        if (data.capacity() < length) data = ByteBuffer.allocateDirect(length * 3 / 2)
        data.clear()
        data.put(message.body, PICTURE_HEADER, length).flip()
        EncodedPicture(data, key, captured, encoded)
    }

    override fun requestKeyFrame() = lostOnError { wire.send(Kind.KeyFrame) }
    override fun setBitrate(kbps: Int) = lostOnError { wire.send(Kind.Bitrate) { writeInt(kbps) } }
    override fun setPaused(paused: Boolean) =
        lostOnError { wire.send(Kind.Pause) { writeBoolean(paused) } }

    override fun close() = wire.close()
}

/** The app's side of the helper's sound. */
internal class RemoteAudio(private val wire: Wire) : AudioSource {
    private val params: AudioParams
    private val data = ByteBuffer.allocateDirect(Kind.Sound.limit)

    init {
        params = lostOnError {
            wire.patienceMillis = OPEN_MILLIS
            wire.send(Kind.Open)
            wire.receive().expect(Kind.Params).reader().run {
                AudioParams(readInt(), readInt(), readInt())
            }
        }
    }

    override fun params(): AudioParams = params

    override fun next(timeoutUs: Long): EncodedSound? = lostOnError {
        wire.patienceMillis = patience(timeoutUs)
        wire.send(Kind.Next) { writeLong(timeoutUs) }
        val message = wire.receive()
        if (message.kind == Kind.Nothing) return@lostOnError null
        message.expect(Kind.Sound)
        if (message.length < Long.SIZE_BYTES) throw IOException("a sound without its header")
        val captured = ByteBuffer.wrap(message.body).long
        data.clear()
        data.put(message.body, Long.SIZE_BYTES, message.length - Long.SIZE_BYTES).flip()
        EncodedSound(data, captured)
    }

    override fun close() = wire.close()
}

/** This message, if it is what the talk calls for. The other end's own words, if it refused. */
internal fun Message.expect(wanted: Kind): Message {
    if (kind == wanted) return this
    if (kind == Kind.Refused) throw refusal()
    throw IOException("a ${kind.name} message instead of ${wanted.name}")
}

internal fun Message.refusal(): BackendException = reader().run {
    val kind = BackendException.Kind.entries.getOrNull(readUnsignedByte())
    BackendException(kind ?: BackendException.Kind.Failed, readText() ?: "The helper refused.")
}

/** To the app a broken connection means that the helper is gone. */
internal inline fun <T> lostOnError(work: () -> T): T = try {
    work()
} catch (e: IOException) {
    throw BackendException(BackendException.Kind.Lost, "farhand's helper on this phone stopped (${e.message}).")
}

private fun DataOutputStream.writeRequest(request: VideoRequest) {
    writeInt(request.screen)
    val codecs = request.codecs.distinct()
    writeByte(codecs.size)
    codecs.forEach { writeByte(it.ordinal) }
    writeInt(request.fitWidth)
    writeInt(request.fitHeight)
    writeInt(request.maxFps)
    writeInt(request.maxKbps)
}

private fun DataInputStream.readRequest() = VideoRequest(
    screen = readInt(),
    codecs = List(readUnsignedByte()) { readCodec() },
    fitWidth = readInt(),
    fitHeight = readInt(),
    maxFps = readInt(),
    maxKbps = readInt(),
)

private fun DataOutputStream.writeParams(params: VideoParams) {
    writeInt(params.screen)
    writeByte(params.codec.ordinal)
    writeInt(params.width)
    writeInt(params.height)
    writeInt(params.fps)
}

private fun DataInputStream.readParams() =
    VideoParams(readInt(), readCodec(), readInt(), readInt(), readInt())

private fun DataInputStream.readCodec(): Codec =
    Codec.entries.getOrNull(readUnsignedByte()) ?: throw IOException("an unknown codec")
