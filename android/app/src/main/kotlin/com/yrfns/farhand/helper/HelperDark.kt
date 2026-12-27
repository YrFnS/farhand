package com.yrfns.farhand.helper

import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Darkness
import com.yrfns.farhand.host.HostReport
import java.io.IOException
import java.lang.reflect.InvocationTargetException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

// The dark screen over a connection to the helper. It is dark for as long as that is open.

/** The helper's side. [start] runs [DarkMain], and [rescue] does its work where it no longer can. */
internal class DarkServer(private val start: () -> Process, private val rescue: () -> Unit) {
    fun serve(wire: Wire) = MediaServer.guarded(wire) {
        val guard = start()
        val says = guard.inputStream.bufferedReader()
        val first = says.readLine()
        if (first != DarkGuard.DARK) {
            throw BackendException(BackendException.Kind.Failed, first ?: "Its screen didn't get dark.")
        }
        wire.send(Kind.Ready)
        val told = CountDownLatch(1)
        val watching = Thread({ watch(guard, says.readLine(), told, wire) }, "farhand-dark").apply { start() }
        val order = try {
            wire.receive().kind
        } catch (_: IOException) {
            // The app is gone.
            Kind.Lock
        }
        told.countDown()
        try {
            guard.outputStream.use { if (order == Kind.Light) it.write("${DarkGuard.LIGHT}\n".toByteArray()) }
        } catch (_: IOException) {
            // It has ended by itself.
        }
        watching.join(PATIENCE_MILLIS)
        if (watching.isAlive) {
            guard.destroy()
            rescue()
        }
        wire.send(Kind.Nothing)
    }

    /** Hears how it ends. Without having been told to, it is either the button or a crash. */
    private fun watch(guard: Process, last: String?, told: CountDownLatch, wire: Wire) {
        guard.waitFor()
        if (told.count == 0L) return
        if (last != DarkGuard.BUTTON) rescue()
        val why = if (last == DarkGuard.BUTTON) {
            "The power button of that phone was pressed, so its screen isn't dark any more."
        } else {
            "What kept that phone's screen dark has ended. The phone was locked."
        }
        try {
            wire.send(Kind.Lit) { writeText(why) }
        } catch (_: IOException) {
            // The app ended meanwhile.
        }
    }

    private companion object {
        const val PATIENCE_MILLIS = 3_000L
    }
}

/** The app's side. */
internal class HelperDark private constructor(private val wire: Wire) : Darkness {
    @Volatile private var told = false
    private val over = CountDownLatch(1)

    override fun hold(): String? = try {
        wire.receive().takeIf { it.kind == Kind.Lit }?.reader()?.readText()
    } catch (_: IOException) {
        if (told) null else "farhand's helper on that phone has ended, and with it the dark screen."
    } finally {
        over.countDown()
    }

    override fun light() = tell(Kind.Light)

    override fun close() {
        if (!told) tell(Kind.Lock)
        wire.close()
    }

    /** Returns once it is done, so that the next one finds the phone as it was. */
    private fun tell(order: Kind) {
        told = true
        try {
            wire.send(order)
            over.await(PATIENCE_MILLIS, TimeUnit.MILLISECONDS)
        } catch (_: IOException) {
            // Without the connection the helper has done so already.
        }
    }

    companion object {
        /** A program that starts anew takes a while on a slow phone. */
        private const val START_MILLIS = 8_000
        private const val PATIENCE_MILLIS = 4_000L

        /** Null when there is no helper. */
        fun open(link: HelperLink): HelperDark? {
            val wire = link.connect(Channel.Dark) ?: return null
            return over(wire)
        }

        fun over(wire: Wire): HelperDark = try {
            lostOnError {
                wire.patienceMillis = START_MILLIS
                wire.receive().expect(Kind.Ready)
                wire.patienceMillis = 0
            }
            HelperDark(wire)
        } catch (e: BackendException) {
            wire.close()
            throw e
        }
    }
}

/** For the viewer, who sees it as it is. */
internal fun whyNot(e: Throwable): String {
    val cause = (e as? InvocationTargetException)?.targetException ?: e
    return if (cause is BackendException) cause.message.orEmpty()
    else "This phone doesn't let farhand switch its screen off (${HostReport.describe(cause)})."
}
