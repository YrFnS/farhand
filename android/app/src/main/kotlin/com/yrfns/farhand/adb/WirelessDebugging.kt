package com.yrfns.farhand.adb

import android.content.ContentResolver
import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.provider.Settings
import com.yrfns.farhand.host.HostStart
import java.io.IOException
import java.net.NetworkInterface
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** Android doesn't turn wireless debugging on in this Wi-Fi before the owner allows it there. */
internal class WifiNotAllowed : IOException("wireless debugging isn't allowed on this Wi-Fi")

/** Android's own switch, for which farhand needs a right that only ADB gives. */
internal class WirelessDebugging(context: Context) {
    private val resolver: ContentResolver = context.contentResolver
    private val prefs = HostStart.prefs(context)
    private val nsd = context.getSystemService(NsdManager::class.java)

    private var on: Boolean
        get() = Settings.Global.getInt(resolver, SWITCH, 0) != 0
        set(value) {
            Settings.Global.putInt(resolver, SWITCH, if (value) 1 else 0)
        }

    /**
     * Turns wireless debugging on, tries [work] with each port where it may
     * listen until one goes well, and turns it off again if it was off.
     *
     * In a Wi-Fi that isn't allowed yet Android asks the owner. For the
     * [patience] in milliseconds this waits for the answer. A yes that comes
     * after it leaves wireless debugging on, which Android does itself.
     */
    fun <T> during(patience: Long, work: (Int) -> T): T {
        val before = on
        try {
            if (!before) {
                prefs.edit().putBoolean(OURS, true).commit()
                on = true
            }
            return search(patience, work)
        } finally {
            if (!before) turnOff()
        }
    }

    /** For a farhand that was stopped while it had this on. */
    fun tidy() {
        if (prefs.getBoolean(OURS, false)) turnOff()
    }

    private fun turnOff() {
        on = false
        prefs.edit().remove(OURS).apply()
    }

    private fun <T> search(patience: Long, work: (Int) -> T): T {
        val found = LinkedBlockingQueue<NsdServiceInfo>()
        val listener = Listener(found)
        nsd.discoverServices(SERVICE, NsdManager.PROTOCOL_DNS_SD, listener)
        try {
            val begun = System.nanoTime()
            var onSince: Long? = null
            var last: IOException? = null
            while (true) {
                val now = System.nanoTime()
                // Without a Wi-Fi, or before the owner's yes, Android turns the switch
                // back off at once. With the yes it turns it on itself.
                if (on) {
                    val since = onSince ?: now.also { onSince = it }
                    if (now - since > SEARCH_MILLIS * NANOS) throw last ?: IOException("wireless debugging wasn't found")
                } else {
                    onSince = null
                    if (now - begun > patience * NANOS) throw WifiNotAllowed()
                }
                val port = found.poll(LOOK_MILLIS, TimeUnit.MILLISECONDS)?.let(::port)
                if (port == null || !on) continue
                try {
                    return work(port)
                } catch (e: IOException) {
                    // Any app may say that it is the debugging, so one no isn't the phone's yet.
                    if (last !is KeyNotTrusted) last = e
                }
            }
        } finally {
            // It throws where the search never began.
            runCatching { nsd.stopServiceDiscovery(listener) }
        }
    }

    /** Null for another device's debugging, or one that has gone. */
    // Its successor exists only since Android 14.
    @Suppress("DEPRECATION")
    private fun port(service: NsdServiceInfo): Int? {
        val answer = CompletableFuture<NsdServiceInfo?>()
        nsd.resolveService(
            service,
            object : NsdManager.ResolveListener {
                override fun onServiceResolved(info: NsdServiceInfo) {
                    answer.complete(info)
                }

                override fun onResolveFailed(info: NsdServiceInfo, why: Int) {
                    answer.complete(null)
                }
            },
        )
        val info = try {
            answer.get(RESOLVE_MILLIS, TimeUnit.MILLISECONDS)
        } catch (_: TimeoutException) {
            null
        } catch (_: ExecutionException) {
            null
        }
        val host = info?.host ?: return null
        return info.port.takeIf { NetworkInterface.getByInetAddress(host) != null }
    }

    private class Listener(private val found: LinkedBlockingQueue<NsdServiceInfo>) : NsdManager.DiscoveryListener {
        override fun onServiceFound(service: NsdServiceInfo) {
            found += service
        }

        override fun onServiceLost(service: NsdServiceInfo) = Unit
        override fun onDiscoveryStarted(type: String) = Unit
        override fun onDiscoveryStopped(type: String) = Unit
        override fun onStartDiscoveryFailed(type: String, why: Int) = Unit
        override fun onStopDiscoveryFailed(type: String, why: Int) = Unit
    }

    private companion object {
        /** `Settings.Global.ADB_WIFI_ENABLED` */
        const val SWITCH = "adb_wifi_enabled"

        /** Whether farhand turned it on, and hasn't turned it off yet. */
        const val OURS = "wirelessDebuggingIsOurs"
        const val SERVICE = "_adb-tls-connect._tcp"
        const val NANOS = 1_000_000L
        const val SEARCH_MILLIS = 15_000L
        const val LOOK_MILLIS = 250L
        const val RESOLVE_MILLIS = 3_000L
    }
}
