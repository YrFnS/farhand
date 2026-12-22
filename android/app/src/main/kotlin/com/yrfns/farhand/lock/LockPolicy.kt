package com.yrfns.farhand.lock

/** When to ask for a finger, face or PIN again. Times are milliseconds since the phone started. */
class LockPolicy {
    private var unlockedAt: Long? = null
    private var leftAt: Long? = null

    fun unlocked(now: Long) {
        unlockedAt = now
        leftAt = null
    }

    /** No screen of the app shows any more. */
    fun left(now: Long) {
        if (leftAt == null) leftAt = now
    }

    /** Whether the app may show. Coming back within `grace` needs no new answer. */
    fun open(now: Long, grace: Long): Boolean {
        if (unlockedAt == null) return false
        val left = leftAt
        if (left != null && now - left > grace) {
            unlockedAt = null
            return false
        }
        leftAt = null
        return true
    }

    /** Whether the owner answered so recently that connecting needs no second question. */
    fun fresh(now: Long): Boolean = unlockedAt?.let { now - it <= FRESH } == true

    fun lock() {
        unlockedAt = null
    }

    private companion object {
        const val FRESH = 60_000L
    }
}
