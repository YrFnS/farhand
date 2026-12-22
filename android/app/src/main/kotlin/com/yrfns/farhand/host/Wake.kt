package com.yrfns.farhand.host

import android.content.Context
import android.os.PowerManager
import com.yrfns.farhand.core.BackendException

internal object Wake {
    private const val MILLIS = 3_000L
    private const val PATIENCE_MILLIS = 700L
    private const val LOOK_MILLIS = 20L

    /**
     * Turns the screen on, or keeps it on a moment longer. Since Android 13 that needs the
     * setup's TURN_SCREEN_ON, and Android says nothing when it is missing.
     */
    @Suppress("DEPRECATION") // The replacements are for an app's own window, and there is none.
    fun screen(context: Context) {
        val power = context.getSystemService(PowerManager::class.java)
        val flags = PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP
        val lock = power.newWakeLock(flags or PowerManager.ON_AFTER_RELEASE, "farhand:wake")
        lock.acquire(MILLIS)
    }

    /** Turns the screen on, and says so when it stays dark. Not for the main thread. */
    fun now(context: Context) {
        screen(context)
        val until = System.nanoTime() + PATIENCE_MILLIS * 1_000_000
        while (!isOn(context)) {
            if (System.nanoTime() > until) {
                throw BackendException(
                    BackendException.Kind.NotAllowed,
                    "The phone's screen is off, and Android doesn't let farhand turn it on. Press its power " +
                        "button, or run farhand's setup from a PC once.",
                )
            }
            Thread.sleep(LOOK_MILLIS)
        }
    }

    /**
     * Keeps the screen from going dark by itself while someone looks at it from afar: Android
     * would lock, and since Android 15 end the sharing. The power button still works.
     */
    @Suppress("DEPRECATION") // As above.
    fun keepOn(context: Context): AutoCloseable {
        val power = context.getSystemService(PowerManager::class.java)
        val lock = power.newWakeLock(PowerManager.SCREEN_DIM_WAKE_LOCK, "farhand:watched")
        lock.setReferenceCounted(false)
        lock.acquire()
        return AutoCloseable { lock.release() }
    }

    fun isOn(context: Context): Boolean =
        context.getSystemService(PowerManager::class.java).isInteractive
}
