package com.yrfns.farhand.helper

import java.io.Closeable
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.io.IOException
import java.net.Socket

/** What a connection between the app and the helper is for. Its first byte. */
internal enum class Channel { Main, Input, Video, Audio, Dark }

/**
 * The messages between the app and the helper: one byte for the kind, four for
 * the length, and that many bytes. Both ends are in the same app file, but the
 * helper has ADB's rights, so it reads as if anyone could be talking.
 */
internal enum class Kind(val limit: Int) {
    // From the helper, on any channel.
    Ready(64),
    Refused(4 * 1024),

    // Main channel.
    Clip(8 * 1024 * 1024),
    ClipPicture(0),
    Quit(0),

    // Input channel, from the app.
    Finger(16),
    Hover(8),
    Middle(9),
    Wheel(16),
    Key(5),
    Text(64 * 1024),
    System(1),
    Release(0),

    // Video and audio channels, from the app. Each Next gets one answer.
    Open(64),
    Next(8),
    KeyFrame(0),
    Bitrate(4),
    Pause(1),

    // And their answers.
    Params(64),
    Picture(16 * 1024 * 1024),
    Sound(8 * 1024),
    Nothing(0),

    // Dark channel, from the app. The answer is Nothing, once it is done.
    Light(0),
    Lock(0),

    // From the helper: it ended by itself, and why.
    Lit(4 * 1024),
}

internal class Message(val kind: Kind, val body: ByteArray, val length: Int = body.size) {
    fun reader(): DataInputStream = DataInputStream(body.inputStream(0, length))
}

/** One connection, after the handshake. Writing is safe from any thread, reading from one. */
internal class Wire(private val socket: Socket) : Closeable {
    private val input = DataInputStream(socket.getInputStream().buffered(64 * 1024))
    private val output = DataOutputStream(socket.getOutputStream().buffered(64 * 1024))
    private var reused = ByteArray(0)

    init {
        socket.tcpNoDelay = true
    }

    /** How long [receive] waits before it takes the other end for dead. 0 is forever. */
    var patienceMillis: Int by socket::soTimeout

    fun send(kind: Kind, write: DataOutputStream.() -> Unit = {}) {
        val body = java.io.ByteArrayOutputStream()
        DataOutputStream(body).write()
        send(kind, body.toByteArray())
    }

    fun send(kind: Kind, body: ByteArray, length: Int = body.size) {
        if (length > kind.limit) throw IOException("a ${kind.name} message is too long")
        synchronized(output) {
            output.writeByte(kind.ordinal)
            output.writeInt(length)
            output.write(body, 0, length)
            output.flush()
        }
    }

    /**
     * The next message. Its body is good until the next call. The length is
     * checked before there is memory for it.
     */
    fun receive(): Message {
        val kind = Kind.entries.getOrNull(input.readUnsignedByte())
            ?: throw IOException("an unknown kind of message")
        val length = input.readInt()
        if (length < 0 || length > kind.limit) throw IOException("a ${kind.name} message is too long")
        if (reused.size < length) reused = ByteArray(maxOf(length, reused.size * 2).coerceAtMost(LARGEST))
        input.readFully(reused, 0, length)
        return Message(kind, reused, length)
    }

    override fun close() = socket.close()

    internal companion object {
        val LARGEST = Kind.entries.maxOf { it.limit }
    }
}

/** Text of any length, or none. `writeUTF` stops at 64 KiB. */
internal fun DataOutputStream.writeText(text: String?) {
    val bytes = text?.toByteArray()
    writeInt(bytes?.size ?: -1)
    if (bytes != null) write(bytes)
}

internal fun DataInputStream.readText(): String? {
    val length = readInt()
    if (length == -1) return null
    // `available` is what is left of the message, whose size was checked.
    if (length < 0 || length > available()) throw EOFException("a text is longer than its message")
    return String(ByteArray(length).also(::readFully))
}
