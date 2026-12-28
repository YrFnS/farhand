package com.yrfns.farhand.checks.host

import com.yrfns.farhand.helper.Channel
import com.yrfns.farhand.helper.Handshake
import com.yrfns.farhand.helper.HelperServer
import com.yrfns.farhand.helper.Kind
import com.yrfns.farhand.helper.Outcome
import com.yrfns.farhand.helper.PeerUid
import com.yrfns.farhand.helper.Wire
import com.yrfns.farhand.helper.fromHex
import com.yrfns.farhand.helper.readText
import com.yrfns.farhand.helper.toHex
import com.yrfns.farhand.helper.writeText
import java.io.File
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.CompletableFuture
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.random.Random

// The helper's side of things over real connections, with a made-up phone behind it.

internal val here: InetAddress = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
internal val token = Handshake.newToken()
private val myUid = File("/proc/self/status").readLines().first { it.startsWith("Uid:") }.split(Regex("\\s+"))[1].toInt()

fun main() {
    peers()
    strangers()
    returns()
}

/** A helper with [serve] behind it, and the words it said. */
internal class Phone(uid: Int = myUid, serve: (Channel, Wire) -> Unit) : AutoCloseable {
    val said = LinkedBlockingQueue<String>()
    val server = HelperServer(token, uid, said::add, serve)

    init {
        Thread(server::run).apply { isDaemon = true }.start()
    }

    fun raw() = Socket(here, server.port).apply { soTimeout = 5_000 }

    fun dial(channel: Channel, with: ByteArray = token): Wire {
        val socket = raw()
        Handshake.ask(socket, with, channel)
        return Wire(socket)
    }

    override fun close() = server.close()
}

private fun peers() {
    check("the kernel's list is read as it is written") {
        // Made by Android's Java: an IPv4 connection in the IPv6 list.
        val list = """
              sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
               0: 0000000000000000FFFF00000100007F:BAB9 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  2000        0 1
               1: 0000000000000000FFFF00000100007F:9C40 0000000000000000FFFF00000100007F:BAB9 01 00000000:00000000 00:00000000 00000000 10234        0 2
               2: 0000000000000000FFFF00000100007F:BAB9 0000000000000000FFFF00000100007F:9C40 01 00000000:00000000 00:00000000 00000000  2000        0 3
        """.trimIndent()
        same(PeerUid.find(list, here, 0x9C40, here, 0xBAB9), 10234)
        same(PeerUid.find(list, here, 0xBAB9, here, 0x9C40), 2000)
        same(PeerUid.find(list, here, 0x9C41, here, 0xBAB9), null)
        same(PeerUid.find("", here, 1, here, 2), null)
        same(PeerUid.find("header\nrubbish\n 1: 2", here, 1, here, 2), null)
    }
    check("this machine's own list names the user of a connection") {
        ServerSocket(0, 1, here).use { server ->
            Socket(here, server.localPort).use { _ -> server.accept().use { same(PeerUid.of(it), myUid) } }
        }
    }
}

private fun strangers() {
    check("the app is served, on the channel it asked for") {
        Phone { channel, wire -> wire.send(Kind.Refused) { writeText(channel.name) } }.use { phone ->
            for (channel in Channel.entries) {
                phone.dial(channel).use { same(it.receive().reader().readText(), channel.name) }
            }
        }
    }
    check("another app is dropped by its user number, token or not") {
        Phone(uid = myUid + 1) { _, _ -> error("served a stranger") }.use { phone ->
            refuses<IOException> { phone.dial(Channel.Input) }
            same(phone.said.poll(5, TimeUnit.SECONDS), "refused: a connection from user $myUid")
        }
    }
    check("a wrong token is dropped and learns nothing") {
        Phone { _, _ -> error("served a stranger") }.use { phone ->
            refuses<IOException> { phone.dial(Channel.Input, Handshake.newToken()) }
            same(phone.said.poll(5, TimeUnit.SECONDS), "refused: wrong token")
        }
    }
    check("rubbish instead of a handshake is dropped") {
        val random = Random(9)
        Phone { _, _ -> error("served a stranger") }.use { phone ->
            repeat(50) {
                phone.raw().use { socket ->
                    socket.getOutputStream().write(random.nextBytes(random.nextInt(1, 200)))
                    socket.shutdownOutput()
                    // Its own nonce, and never a proof.
                    check(socket.getInputStream().readAllOrReset() <= 16)
                }
            }
        }
    }
    check("one who says nothing, or one byte at a time, is dropped in time") {
        Phone { _, _ -> error("served a stranger") }.use { phone ->
            val began = System.nanoTime()
            val slow = Thread {
                try {
                    phone.raw().use { socket ->
                        repeat(60) {
                            socket.getOutputStream().write(0)
                            Thread.sleep(200)
                        }
                    }
                } catch (_: IOException) {
                    // Dropped, as it should be.
                }
            }.apply { isDaemon = true; start() }
            phone.raw().use { it.getInputStream().readAllOrReset() }
            slow.join(6_000)
            check(!slow.isAlive) { "the slow one still talks" }
            val took = (System.nanoTime() - began) / 1_000_000
            check(took in 2_000..5_500) { "$took ms" }
        }
    }
    check("strangers who hold on don't lock the app out for long") {
        Phone { _, wire -> wire.send(Kind.Ready) }.use { phone ->
            val crowd = List(30) { phone.raw() }
            Thread.sleep(3_500)
            phone.dial(Channel.Input).use { same(it.receive().kind, Kind.Ready) }
            crowd.forEach { it.close() }
        }
    }
    check("something else on the helper's port is not taken for it") {
        ServerSocket(0, 1, here).use { server ->
            val heard = CompletableFuture<ByteArray>()
            Thread {
                server.accept().use { socket ->
                    socket.getOutputStream().write(ByteArray(16))
                    val said = ByteArray(49).also { java.io.DataInputStream(socket.getInputStream()).readFully(it) }
                    socket.getOutputStream().write(said.copyOfRange(17, 49))
                    heard.complete(said)
                }
            }.start()
            Socket(here, server.localPort).use { socket ->
                refuses<IOException> { Handshake.ask(socket, token, Channel.Input) }
            }
            check(token.toHex() !in heard.get(5, TimeUnit.SECONDS).toHex()) { "the token went over the wire" }
        }
    }
    check("a token survives being written down") {
        same(token.toHex().fromHex().toList(), token.toList())
        same(token.toHex().length, 64)
    }
}

private fun returns() {
    check("only what may pass by itself is tried again, and not for ever") {
        same((1..4).map(Outcome.Failed::restMillis), listOf(5_000L, 20_000L, 60_000L, null))
        // Each try on a Wi-Fi that isn't allowed would make Android ask again.
        for (outcome in Outcome.entries - Outcome.Failed) same(outcome.restMillis(1), null)
    }
}

private fun java.io.InputStream.readAllOrReset(): Int {
    var all = 0
    try {
        while (true) {
            val got = read(ByteArray(256))
            if (got < 0) return all
            all += got
        }
    } catch (_: IOException) {
        return all
    }
}
