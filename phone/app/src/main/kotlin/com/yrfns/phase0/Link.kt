package com.yrfns.phase0

import java.io.BufferedInputStream
import java.io.Closeable
import java.io.DataInputStream
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import kotlin.math.ceil

/** Where the PC's share of one tap went, in microseconds since the tap reached it. */
data class PcTimes(val tap: Int, val clicked: Int, val drawn: Int, val encoded: Int)

/**
 * The phone's end of the connection to `phase0-pc`. `pc/src/protocol.rs` is the other half.
 * No Android here, so it can be tried on a PC.
 */
class Link private constructor(
    private val socket: Socket,
    private val input: DataInputStream,
    val width: Int,
    val height: Int,
) : Closeable {

    interface Listener {
        fun onConfig(data: ByteArray)

        /** [times] is null unless this is the first frame that shows a tap. */
        fun onFrame(data: ByteArray, times: PcTimes?)

        fun onPong(number: Int)
    }

    fun tap(number: Int) = request(TAP, number)

    fun ping(number: Int) = request(PING, number)

    @Synchronized
    private fun request(kind: Byte, number: Int) {
        socket.getOutputStream().write(ByteBuffer.allocate(5).put(kind).putInt(number).array())
    }

    /** Reads until the connection ends, which throws. */
    fun read(listener: Listener): Nothing {
        while (true) {
            val kind = input.readByte()
            val length = input.readInt()
            if (length !in 0..LARGEST) throw IOException("the PC sent a broken message")
            when (kind) {
                CONFIG -> listener.onConfig(ByteArray(length).also(input::readFully))
                FRAME -> {
                    val times = PcTimes(input.readInt(), input.readInt(), input.readInt(), input.readInt())
                    val data = ByteArray(length - FRAME_HEAD).also(input::readFully)
                    listener.onFrame(data, times.takeIf { it.tap != 0 })
                }
                PONG -> listener.onPong(input.readInt())
                else -> throw IOException("the PC sent an unknown message $kind")
            }
        }
    }

    override fun close() = socket.close()

    companion object {
        private const val TAP: Byte = 1
        private const val PING: Byte = 2
        private const val CONFIG: Byte = 1
        private const val FRAME: Byte = 2
        private const val PONG: Byte = 3
        private const val FRAME_HEAD = 16
        private const val LARGEST = 32 * 1024 * 1024
        private const val CONNECT_MILLIS = 5_000

        /** The PC tries its encoders before it answers, which can take a while. */
        private const val WELCOME_MILLIS = 30_000

        fun open(host: String, port: Int, code: String): Link {
            val socket = Socket()
            try {
                socket.tcpNoDelay = true
                socket.connect(InetSocketAddress(host, port), CONNECT_MILLIS)
                socket.getOutputStream().write(code.toByteArray(Charsets.US_ASCII))
                socket.soTimeout = WELCOME_MILLIS
                val input = DataInputStream(BufferedInputStream(socket.getInputStream(), 1 shl 18))
                val welcome = ByteArray(4)
                try {
                    input.readFully(welcome)
                } catch (e: IOException) {
                    throw IOException("the PC closed the connection: wrong code, or see its window", e)
                }
                if (!welcome.contentEquals("OK00".toByteArray())) throw IOException("that isn't phase0-pc")
                val link = Link(socket, input, input.readInt(), input.readInt())
                socket.soTimeout = 0
                return link
            } catch (e: IOException) {
                socket.close()
                throw e
            }
        }
    }
}

/** The value that [percent] of the numbers don't pass. NaN when there is none. */
fun List<Double>.percentile(percent: Int): Double =
    if (isEmpty()) Double.NaN else sorted()[ceil(size * percent / 100.0).toInt().coerceAtLeast(1) - 1]

/** "typical 41.2 ms, worst 5% 63.0 ms" */
fun List<Double>.spread(): String =
    if (isEmpty()) "no result" else "typical %.1f ms, worst 5%% %.1f ms".format(percentile(50), percentile(95))
