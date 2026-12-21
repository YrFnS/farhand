package com.yrfns.farhand.viewer

import com.yrfns.farhand.core.EndReason

/** How long to wait before the next try to connect again. */
class Backoff {
    private var tries = 0

    fun next(): Long {
        val wait = FIRST shl tries.coerceAtMost(STEPS)
        tries++
        return wait.coerceAtMost(LAST)
    }

    /** Call with how long a session held. A short one doesn't count as a success. */
    fun held(millis: Long) {
        if (millis >= STABLE) tries = 0
    }

    fun reset() {
        tries = 0
    }

    companion object {
        private const val FIRST = 500L
        private const val LAST = 15_000L
        private const val STEPS = 5
        private const val STABLE = 10_000L

        /** Only a lost connection is tried again. The rest is somebody's decision. */
        fun retries(reason: EndReason): Boolean = when (reason) {
            EndReason.Failed -> true
            EndReason.Closed, EndReason.Stopped, EndReason.NotAllowed,
            EndReason.Unpaired, EndReason.Version,
            -> false
        }
    }
}
