package com.yrfns.farhand.viewer

/**
 * Tries until it works or [limit] nanoseconds have passed. Between the tries it holds nothing, so
 * whoever needs the same lock gets it.
 */
class Patience(
    private val limit: Long,
    private val now: () -> Long = System::nanoTime,
    private val rest: () -> Unit = { Thread.sleep(REST_MILLIS) },
) {
    /** False when time ran out. `attempt` says whether it is settled, for good or for bad. */
    fun until(attempt: () -> Boolean): Boolean {
        val end = now() + limit
        while (!attempt()) {
            if (now() - end >= 0) return false
            rest()
        }
        return true
    }

    private companion object {
        const val REST_MILLIS = 2L
    }
}
