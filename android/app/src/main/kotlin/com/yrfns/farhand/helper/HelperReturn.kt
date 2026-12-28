package com.yrfns.farhand.helper

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.provider.Settings
import com.yrfns.farhand.adb.AdbLine
import com.yrfns.farhand.adb.KeyNotTrusted
import com.yrfns.farhand.adb.KeyVault
import com.yrfns.farhand.adb.WifiNotAllowed
import com.yrfns.farhand.adb.WirelessDebugging
import com.yrfns.farhand.host.HostChanges
import com.yrfns.farhand.host.HostStart
import java.io.IOException
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit

/**
 * Starts the helper again after a restart of the phone or an update, without
 * a computer. Off until the owner sets it up from one: for that a computer
 * gives farhand the right to Android's switch for wireless debugging, and
 * Android asks whether to trust farhand's own key.
 *
 * Then, at each start, farhand turns wireless debugging on for a few seconds,
 * goes in with its key as a computer would, starts the helper as the setup
 * script does, and turns it off again.
 */
internal class HelperReturn private constructor(private val context: Context) {
    private val prefs = HostStart.prefs(context)
    private val vault = KeyVault(context)
    private val wireless = WirelessDebugging(context)
    private val link = HelperLink.of(context)

    /** Ends the wait for the next Wi-Fi, also when this was turned off. */
    private val again = Semaphore(0)
    private var waiting = false

    /** Whether wireless debugging may be on for a reason. */
    @Volatile private var busy = false

    val on: Boolean get() = prefs.getBoolean(ON, false)

    /** How the last try went. */
    var outcome: Outcome
        get() = Outcome.entries.find { it.name == prefs.getString(OUTCOME, null) } ?: Outcome.Never
        private set(value) {
            prefs.edit().putString(OUTCOME, value.name).apply()
            HostChanges.tell()
        }

    /** The phone or farhand has started. Returns at once. */
    fun phoneIsUp(): Unit = synchronized(this) {
        tidy()
        if (!on || waiting) return
        waiting = true
        Thread(::stay, "farhand-return").apply { isDaemon = true }.start()
    }

    /** After a farhand that was stopped in the middle of it. */
    private fun tidy() {
        if (busy) return
        try {
            wireless.tidy()
        } catch (_: SecurityException) {
            // The right was taken back, and with it Android turned nothing on.
        }
        // The setup's last step didn't get to its end, so nothing of it stays.
        if (!on && prefs.getBoolean(KEYS_CHANGED, false)) forget()
    }

    private fun stay() {
        val networks = context.getSystemService(ConnectivityManager::class.java)
        val wifi = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = again.release()
        }
        try {
            // The process may have started anew while the helper went on.
            link.find()
            if (link.alive) return
            outcome = Outcome.Waiting
            again.drainPermits()
            networks.registerNetworkCallback(
                NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), wifi,
            )
            var tries = 0
            again.acquire()
            while (on && !link.alive) {
                // One that comes while this goes on is worth the next.
                again.drainPermits()
                outcome = busily(::attempt)
                val rest = outcome.restMillis(++tries)
                if (outcome == Outcome.Started) return
                // Another Wi-Fi is always worth a new try.
                if (rest == null) again.acquire().also { tries = 0 } else again.tryAcquire(rest, TimeUnit.MILLISECONDS)
            }
        } catch (_: SecurityException) {
            // The right was taken back, as by the setup's "undo".
            outcome = Outcome.NoRight
        } catch (_: RuntimeException) {
            // Android's own parts throw what they like, and it would end the whole app here.
            outcome = Outcome.Failed
        } finally {
            runCatching { networks.unregisterNetworkCallback(wifi) }
            synchronized(this) { waiting = false }
        }
    }

    private fun <T> busily(work: () -> T): T {
        busy = true
        try {
            return work()
        } finally {
            busy = false
        }
    }

    /** The owner has a while to allow this Wi-Fi. */
    private fun attempt(): Outcome {
        val key = vault.read() ?: return Outcome.KeyRefused
        // Without it the helper would end with wireless debugging, and it is the owner's to turn on.
        if (Settings.Global.getInt(context.contentResolver, Settings.Global.ADB_ENABLED, 0) == 0) return Outcome.DebuggingOff
        val said = try {
            wireless.during(ASK_MILLIS.toLong()) { port -> AdbLine.open(port, key).use { it.run(START) } }
        } catch (_: KeyNotTrusted) {
            return Outcome.KeyRefused
        } catch (_: WifiNotAllowed) {
            return Outcome.WifiNotAllowed
        } catch (_: IOException) {
            return Outcome.Failed
        }
        link.find()
        if (link.alive) return Outcome.Started
        return if (said.contains("No such file")) Outcome.NoScript else Outcome.Failed
    }

    /**
     * From a computer: Android asks whether to trust a new key, of which it
     * shows what [show] is told. Throws unless the owner says yes.
     */
    fun introduce(port: Int, show: (String) -> Unit) {
        val key = vault.make()
        show(key.fingerprint)
        try {
            AdbLine.introduce(port, key, ASK_MILLIS)
        } catch (e: IOException) {
            forget()
            throw e
        }
    }

    /** From a computer: goes the whole way once, and from then on at each start. */
    fun rehearse(): Outcome = busily {
        val before = Settings.Global.getString(context.contentResolver, KEYS_LAST)
        // Android forgets a key that came in over wireless debugging alone after a week.
        if (before != FOR_GOOD) {
            prefs.edit().putString(KEYS_LASTED, before).putBoolean(KEYS_CHANGED, true).apply()
            Settings.Global.putString(context.contentResolver, KEYS_LAST, FOR_GOOD)
        }
        val result = attempt()
        if (result == Outcome.Started) prefs.edit().putBoolean(ON, true).apply() else forget()
        outcome = result
        result
    }

    /** Turns it off, and throws the key away: to turn it on again takes the computer. */
    fun forget() {
        prefs.edit().remove(ON).remove(OUTCOME).apply()
        again.release()
        if (prefs.getBoolean(KEYS_CHANGED, false)) {
            try {
                Settings.Global.putString(context.contentResolver, KEYS_LAST, prefs.getString(KEYS_LASTED, null))
            } catch (_: SecurityException) {
                // The right went first. "undo" asks for this before it takes it.
            }
            prefs.edit().remove(KEYS_CHANGED).remove(KEYS_LASTED).apply()
        }
        if (!busy) runCatching { wireless.tidy() }
        // Last, as a broken key store throws.
        runCatching { vault.forget() }
        HostChanges.tell()
    }

    companion object {
        private const val ON = "helperReturns"
        private const val OUTCOME = "helperReturn"
        private const val KEYS_CHANGED = "keysLastChanged"
        private const val KEYS_LASTED = "keysLasted"

        /** Where the setup leaves its script. */
        private const val START = "sh /data/local/tmp/farhand-setup.sh helper"

        /** `Settings.Global.ADB_ALLOWED_CONNECTION_TIME`, and its value for no end. */
        private const val KEYS_LAST = "adb_allowed_connection_time"
        private const val FOR_GOOD = "0"

        /** How long the owner has to answer one of Android's questions. */
        private const val ASK_MILLIS = 60_000

        @Volatile
        private var instance: HelperReturn? = null

        fun of(context: Context): HelperReturn = instance ?: synchronized(this) {
            instance ?: HelperReturn(context.applicationContext).also { instance = it }
        }
    }
}
