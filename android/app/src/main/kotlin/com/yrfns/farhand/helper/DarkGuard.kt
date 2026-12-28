package com.yrfns.farhand.helper

import java.io.InputStream
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/**
 * Keeps the phone's screen dark. It runs in a program of its own beside the helper, as neither may
 * leave the owner with a dark phone: when the helper ends, this one locks the phone and gives the
 * screen back, and when this one does, the helper does it.
 */
internal class DarkGuard(
    private val power: (on: Boolean) -> Unit,
    private val isOn: () -> Boolean,
    private val lock: () -> Unit,
) {
    /** Until [orders] says [LIGHT] or ends. What becomes of it goes to [say], a line each. */
    fun hold(orders: InputStream, say: (String) -> Unit) {
        val heard = LinkedBlockingQueue<String>()
        Thread({ heard.put(orders.bufferedReader().readLine().orEmpty()) }, "farhand-orders")
            .apply { isDaemon = true }.start()
        try {
            power(false)
        } catch (e: Throwable) {
            // One display may be dark and another not.
            power(true)
            throw e
        }
        say(DARK)
        var since = System.nanoTime()
        while (true) {
            when (heard.poll(LOOK_MILLIS, TimeUnit.MILLISECONDS)) {
                // Someone pressed the power button. The phone sleeps now, and Android lights the
                // screen when it wakes.
                null -> {
                    if (!isOn()) return say(BUTTON)
                    // Android lights a display itself, as when the phone is unfolded.
                    if (System.nanoTime() - since > AGAIN_MILLIS * 1_000_000) {
                        power(false)
                        since = System.nanoTime()
                    }
                }
                LIGHT -> return power(true)
                else -> return end()
            }
        }
    }

    /** Locks the phone, which then sleeps. One that doesn't is lit all the same. */
    fun end() {
        try {
            if (isOn()) lock()
            val until = System.nanoTime() + SLEEPS_MILLIS * 1_000_000
            while (isOn() && System.nanoTime() < until) Thread.sleep(STEP_MILLIS)
        } finally {
            if (isOn()) power(true)
        }
    }

    companion object {
        const val DARK = "dark"
        const val BUTTON = "button"
        const val LIGHT = "light"
        private const val LOOK_MILLIS = 50L
        private const val AGAIN_MILLIS = 1_000L
        private const val SLEEPS_MILLIS = 1_500L
        private const val STEP_MILLIS = 20L

        /** The real phone. */
        fun ofThisPhone() = DarkGuard(ShellPanel::power, ShellHand::isOn, ShellHand::lock)
    }
}
