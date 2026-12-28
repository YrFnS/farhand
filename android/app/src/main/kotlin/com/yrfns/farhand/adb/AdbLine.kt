package com.yrfns.farhand.adb

import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.DataInputStream
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** This phone doesn't know farhand's key, or not any more. */
internal class KeyNotTrusted : IOException("this phone doesn't trust farhand's key")

/**
 * A line to the debugging of the phone that this runs on, which gives what
 * runs there ADB's rights. It talks to this phone and to nothing else.
 *
 * Written after `protocol.txt` and the source of Android's own ADB.
 */
internal class AdbLine private constructor(private val plain: Socket, most: Long) : Closeable {
    private var socket = plain
    private var input = DataInputStream(socket.getInputStream())

    /** Another app may listen there and talk without end, while debugging is on. */
    private val limit = Thread({
        try {
            Thread.sleep(most)
            // Below the encryption, which would wait for its turn.
            plain.close()
        } catch (_: InterruptedException) {
            // It is over in time.
        }
    }, "farhand-adb-limit").apply { isDaemon = true; start() }

    /** Runs one command and gives what it said. It must end by itself. */
    fun run(command: String): String {
        socket.soTimeout = COMMAND_MILLIS
        send(OPEN, STREAM, 0, "exec:$command\u0000".toByteArray())
        val said = ByteArrayOutputStream()
        while (true) {
            val packet = receive()
            when (packet.command) {
                // Ours is taken, and there is nothing more to send.
                OKAY -> Unit
                WRITE -> {
                    if (said.size() < MOST_SAID) said.write(packet.body)
                    send(OKAY, STREAM, packet.first)
                }
                CLOSE -> return said.toString("UTF-8")
                else -> throw IOException("the phone's debugging said something else")
            }
        }
    }

    override fun close() {
        limit.interrupt()
        socket.close()
    }

    /** What follows is encrypted, and each side has shown its key. */
    private fun encrypt(key: AdbKey) {
        send(ENCRYPT, ENCRYPT_VERSION, 0)
        socket = AdbTls.over(socket, key)
        input = DataInputStream(socket.getInputStream())
    }

    private fun send(command: Int, first: Int, second: Int, body: ByteArray = ByteArray(0)) {
        val packet = ByteBuffer.allocate(HEADER_BYTES + body.size).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(command).putInt(first).putInt(second).putInt(body.size)
            .putInt(body.sumOf { it.toInt() and 0xff }).putInt(command.inv()).put(body)
        socket.getOutputStream().run {
            write(packet.array())
            flush()
        }
    }

    private fun receive(): Packet {
        val header = ByteArray(HEADER_BYTES).also(input::readFully)
        val numbers = ByteBuffer.wrap(header).order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
        val length = numbers[3]
        if (numbers[5] != numbers[0].inv() || length !in 0..MOST_BYTES) throw IOException("that isn't the phone's debugging")
        return Packet(numbers[0], numbers[1], ByteArray(length).also(input::readFully))
    }

    private class Packet(val command: Int, val first: Int, val body: ByteArray)

    companion object {
        private const val CONNECT = 0x4e584e43
        private const val AUTH = 0x48545541
        private const val ENCRYPT = 0x534c5453
        private const val OPEN = 0x4e45504f
        private const val OKAY = 0x59414b4f
        private const val WRITE = 0x45545257
        private const val CLOSE = 0x45534c43

        private const val VERSION = 0x01000001
        private const val ENCRYPT_VERSION = 0x01000000
        private const val PUBLIC_KEY = 3

        /** One command a line, so one number does. */
        private const val STREAM = 1
        private const val HEADER_BYTES = 24
        private const val MOST_BYTES = 256 * 1024
        private const val MOST_SAID = 64 * 1024
        private const val CONNECT_MILLIS = 3_000

        /** The helper takes up to ten seconds to start, and a phone that just started is busy. */
        private const val COMMAND_MILLIS = 30_000
        private const val MOST_MILLIS = 45_000L

        /** Through wireless debugging, which listens on [port]. It breaks after [most] milliseconds. */
        fun open(port: Int, key: AdbKey, most: Long = MOST_MILLIS): AdbLine = started(port, most) { line ->
            if (line.receive().command != ENCRYPT) throw IOException("that isn't wireless debugging")
            line.encrypt(key)
            // Android looks at the key only after its own side of the handshake
            // is done, and hangs up on one that it doesn't know.
            val answer = try {
                line.receive()
            } catch (e: SocketTimeoutException) {
                throw e
            } catch (_: IOException) {
                throw KeyNotTrusted()
            }
            if (answer.command != CONNECT) throw IOException("wireless debugging said something else")
            line
        }

        /**
         * Has Android ask the owner whether to trust [key], and waits up to
         * [patience] for the yes. Only the older, open way of debugging over a
         * network asks, and it listens on [port] only while a computer says so.
         *
         * It never signs anything there: what listens could pass a signature
         * on and get in with it.
         */
        fun introduce(port: Int, key: AdbKey, patience: Int): Unit = started(port, patience + MOST_MILLIS) { line ->
            if (line.receive().command != AUTH) throw IOException("the phone's debugging asks for no key")
            line.send(AUTH, PUBLIC_KEY, 0, "${key.line}\u0000".toByteArray())
            line.socket.soTimeout = patience
            val answer = try {
                line.receive()
            } catch (_: SocketTimeoutException) {
                throw KeyNotTrusted()
            }
            if (answer.command != CONNECT) throw KeyNotTrusted()
            line.close()
        }

        private fun <T> started(port: Int, most: Long, talk: (AdbLine) -> T): T {
            val socket = Socket()
            var line: AdbLine? = null
            try {
                val here = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
                socket.connect(InetSocketAddress(here, port), CONNECT_MILLIS)
                socket.soTimeout = CONNECT_MILLIS
                socket.tcpNoDelay = true
                line = AdbLine(socket, most)
                line.send(CONNECT, VERSION, MOST_BYTES, "host::\u0000".toByteArray())
                return talk(line)
            } catch (e: Exception) {
                line?.close() ?: socket.close()
                throw e
            }
        }
    }
}
