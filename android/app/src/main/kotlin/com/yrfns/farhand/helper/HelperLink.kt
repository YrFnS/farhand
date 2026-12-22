package com.yrfns.farhand.helper

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.yrfns.farhand.host.HostChanges
import com.yrfns.farhand.host.HostStart
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket

/**
 * The app's line to the helper. One connection stays open for as long as the
 * helper lives: it brings copies, and its end says that the helper is gone.
 */
internal class HelperLink private constructor(context: Context) {
    private val prefs = HostStart.prefs(context)
    private var main: Wire? = null
    private var joining = false

    /** Counts the helpers that said hello. */
    private var offers = 0

    /** The first try of this [wake] isn't over. */
    private var looking = false
    private val lock = Object()

    @Volatile
    var alive = false
        private set

    /** The helper runs, but this phone doesn't let it touch. */
    @Volatile
    var touchRefused = false

    /** How the last try to reach the helper went, for [com.yrfns.farhand.host.HostReport]. */
    @Volatile
    private var lastTry = "not looked for"

    val story: String
        get() = when {
            !prefs.contains(TOKEN) -> "never started on this phone"
            alive -> if (touchRefused) "runs, but this phone doesn't let it touch" else "runs"
            else -> "not there: $lastTry"
        }

    /** Text and HTML that were copied on the phone. */
    @Volatile
    var onClip: (String?, String?) -> Unit = { _, _ -> }

    @Volatile
    var onClipPicture: () -> Unit = {}

    /** The helper has started and says where it listens. */
    fun offered(port: Int, token: ByteArray) {
        prefs.edit().putInt(PORT, port).putString(TOKEN, token.toHex()).apply()
        // An older helper has ended by now, or is about to.
        synchronized(lock) {
            offers++
            main
        }?.close()
        wake()
    }

    /** Looks for the helper, unless it is there. Returns at once. */
    fun wake(): Unit = synchronized(lock) {
        if (joining || !prefs.contains(TOKEN)) return
        joining = true
        looking = true
        Thread(::stay, "farhand-helper").apply { isDaemon = true }.start()
    }

    /** As [wake], but waits until it is known whether the helper is there. */
    fun find() {
        wake()
        val until = System.nanoTime() + FIND_MILLIS * 1_000_000
        synchronized(lock) {
            while (looking) {
                val rest = (until - System.nanoTime()) / 1_000_000
                if (rest <= 0) return
                lock.wait(rest)
            }
        }
    }

    private fun looked() = synchronized(lock) {
        looking = false
        lock.notifyAll()
    }

    /** One connection of its own for one job, or null without a helper. */
    fun connect(channel: Channel): Wire? {
        if (!alive) return null
        return try {
            dial(channel)
        } catch (_: IOException) {
            null
        }
    }

    fun quit() {
        val wire = synchronized(lock) { main } ?: return
        // Not on the caller's thread, which may be the one that draws.
        Thread({
            try {
                wire.send(Kind.Quit)
            } catch (_: IOException) {
                // It has ended already.
            }
        }, "farhand-quit").start()
    }

    /** On a thread of its own, until the helper ends. */
    private fun stay() {
        var tries = 0
        var seen = 0
        while (true) {
            // A new helper's word can come while this waits for the old one.
            synchronized(lock) {
                if (offers != seen) tries = 0
                seen = offers
                if (tries >= TRIES) {
                    joining = false
                    return
                }
            }
            try {
                dial(Channel.Main).use { wire ->
                    synchronized(lock) { main = wire }
                    tries = 0
                    touchRefused = false
                    alive = true
                    lastTry = "it ended"
                    looked()
                    HostChanges.tell()
                    while (true) hear(wire.receive())
                }
            } catch (e: IOException) {
                if (!alive) lastTry = "${e.javaClass.simpleName}: ${e.message}"
                tries++
            } finally {
                looked()
                synchronized(lock) { main = null }
                if (alive) {
                    alive = false
                    HostChanges.tell()
                }
            }
            Thread.sleep(AGAIN_MILLIS)
        }
    }

    private fun hear(message: Message) {
        when (message.kind) {
            Kind.Clip -> message.reader().run { onClip(readText(), readText()) }
            Kind.ClipPicture -> onClipPicture()
            else -> throw IOException("a ${message.kind.name} message on the main channel")
        }
    }

    private fun dial(channel: Channel): Wire {
        val port = prefs.getInt(PORT, 0)
        val token = prefs.getString(TOKEN, null)?.fromHex() ?: throw IOException("no helper yet")
        val socket = Socket()
        try {
            val here = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
            socket.connect(InetSocketAddress(here, port), CONNECT_MILLIS)
            Handshake.ask(socket, token, channel)
            return Wire(socket)
        } catch (e: Exception) {
            socket.close()
            throw e
        }
    }

    companion object {
        private const val PORT = "helperPort"
        private const val TOKEN = "helperToken"
        private const val CONNECT_MILLIS = 1_000
        private const val FIND_MILLIS = 1_500L
        private const val TRIES = 3
        private const val AGAIN_MILLIS = 300L

        @Volatile
        private var instance: HelperLink? = null

        fun of(context: Context): HelperLink = instance ?: synchronized(this) {
            instance ?: HelperLink(context.applicationContext).also {
                instance = it
                it.wake()
            }
        }
    }
}

/**
 * Hears from the helper when it has started. Only holders of the DUMP
 * permission can call it, which is ADB and the system: any other app could
 * otherwise pass itself off as the helper and be told what is typed.
 */
class HelperReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val token = intent.getStringExtra(EXTRA_TOKEN) ?: return
        val port = intent.getIntExtra(EXTRA_PORT, 0)
        if (port !in 1..65_535 || !token.matches(Regex("[0-9a-f]{${Handshake.TOKEN_BYTES * 2}}"))) return
        HelperLink.of(context).offered(port, token.fromHex())
    }

    internal companion object {
        const val EXTRA_TOKEN = "token"
        const val EXTRA_PORT = "port"
    }
}
