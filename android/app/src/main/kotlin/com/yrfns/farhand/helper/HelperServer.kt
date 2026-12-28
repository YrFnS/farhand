package com.yrfns.farhand.helper

import java.io.Closeable
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.Semaphore

/**
 * Listens inside the phone only, and serves only the app: whoever connects
 * must be it by its user number and must know the token. [serve] runs on a
 * thread of its own for each connection and ends with it.
 */
internal class HelperServer(
    private val token: ByteArray,
    private val appUid: Int,
    private val say: (String) -> Unit,
    private val serve: (Channel, Wire) -> Unit,
) : Closeable {
    private val server = ServerSocket(0, 8, InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1)))
    private val places = Semaphore(MOST_CONNECTIONS)
    val port: Int get() = server.localPort

    /** Until [close]. */
    fun run() {
        while (!server.isClosed) {
            val socket = try {
                server.accept()
            } catch (e: IOException) {
                if (!server.isClosed) say("can't listen any more: ${e.message}")
                return
            }
            if (!places.tryAcquire()) {
                socket.close()
                continue
            }
            Thread({ talk(socket) }, "farhand-serve").start()
        }
    }

    private fun talk(socket: Socket) {
        try {
            socket.use {
                val uid = PeerUid.of(it)
                // Without the kernel's list the token alone has to do.
                if (uid != null && uid != appUid) throw IOException("a connection from user $uid")
                val channel = Handshake.answer(it, token)
                Wire(it).use { wire -> serve(channel, wire) }
            }
        } catch (e: IOException) {
            // Closing is how every connection ends, so only strangers are worth a line.
            if (e !is java.io.EOFException && e !is java.net.SocketException) say("refused: ${e.message}")
        } catch (e: Exception) {
            // One broken job must not end the others. The type alone is said,
            // because a message could hold what was typed.
            say("a connection failed: ${e.javaClass.name}")
        } catch (e: LinkageError) {
            say("this Android lacks something: ${e.message}")
        } finally {
            places.release()
        }
    }

    override fun close() = server.close()

    private companion object {
        /** Main, input, video, audio and dark, for two sessions, and one that is ending. */
        const val MOST_CONNECTIONS = 12
    }
}
