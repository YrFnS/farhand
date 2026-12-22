package com.yrfns.farhand.host

import android.content.Context
import android.os.PowerManager

internal object Wake {
    private const val MILLIS = 3_000L

    /** Turns the screen on, or keeps it on a moment longer. */
    fun screen(context: Context) {
        val power = context.getSystemService(PowerManager::class.java)
        @Suppress("DEPRECATION") // The replacement is for an app's own window, and there is none.
        val flags = PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP
        val lock = power.newWakeLock(flags or PowerManager.ON_AFTER_RELEASE, "farhand:wake")
        lock.acquire(MILLIS)
    }

    fun isOn(context: Context): Boolean =
        context.getSystemService(PowerManager::class.java).isInteractive
}
