package com.yrfns.farhand.helper

import java.io.File
import java.io.IOException
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Which app is at the other end of a connection inside this phone. */
internal object PeerUid {
    /** The kernel's lists of connections. IPv4 ones made by Java are in either. */
    private val LISTS = listOf("/proc/net/tcp6", "/proc/net/tcp")

    /** Null when the lists can't be read, and -1 when they don't have the connection. */
    fun of(socket: Socket): Int? {
        val texts = LISTS.mapNotNull {
            try {
                File(it).readText()
            } catch (_: IOException) {
                null
            }
        }
        if (texts.isEmpty()) return null
        // The peer's own end: its local address is our remote one.
        return texts.firstNotNullOfOrNull {
            find(it, socket.inetAddress, socket.port, socket.localAddress, socket.localPort)
        } ?: -1
    }

    fun find(list: String, local: InetAddress, localPort: Int, remote: InetAddress, remotePort: Int): Int? {
        val ours = names(local, localPort)
        val theirs = names(remote, remotePort)
        return list.lineSequence().drop(1).firstNotNullOfOrNull { line ->
            val parts = line.trim().split(Regex("\\s+"))
            if (parts.size > 7 && parts[1] in ours && parts[2] in theirs) parts[7].toIntOrNull() else null
        }
    }

    /** An address as the lists write it: 32-bit words in the machine's order, in hexadecimal. */
    private fun names(address: InetAddress, port: Int): Set<String> {
        val end = ":%04X".format(port)
        return when (address) {
            is Inet4Address -> {
                val mapped = ByteArray(10) + byteArrayOf(-1, -1) + address.address
                setOf(words(address.address) + end, words(mapped) + end)
            }
            is Inet6Address -> setOf(words(address.address) + end)
            else -> emptySet()
        }
    }

    private fun words(bytes: ByteArray): String {
        val buffer = ByteBuffer.wrap(bytes).order(ByteOrder.nativeOrder())
        return (0 until bytes.size / 4).joinToString("") { "%08X".format(buffer.getInt(it * 4)) }
    }
}
