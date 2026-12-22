package com.yrfns.farhand.host

/**
 * Decides when a picture of the screen goes into the encoder. Most encoders
 * give each picture back before they need the next, and then one goes in at a
 * time: the newest there is, not one that has waited. Others keep a few, which
 * this finds out by itself. Pictures of the screen are counted as they
 * arrive, and times are in nanoseconds.
 */
internal class Pace(fps: Int) {
    sealed interface Next {
        /** Encode the picture that arrived last, even if that was done before. */
        data object Draw : Next

        /** Look again after so long, or as soon as a new picture is there. */
        data class Rest(val nanos: Long, val untilNew: Boolean) : Next

        /** Look again when the encoder has given something. */
        data object Take : Next

        /** The encoder doesn't work any more. */
        data object Stuck : Next
    }

    private val between = 900_000_000L / fps
    private var drawnNanos = Long.MIN_VALUE / 2

    /** Since when the encoder has given nothing although it should. */
    private var owedNanos = 0L

    /** The times on the last picture that went in, the last that is waited for, and the last that came. */
    private var stamp = 0L
    private var wanted = 0L
    private var given = 0L

    /** How many pictures the encoder keeps for itself. */
    private var kept = 0

    /** How many pictures are in the encoder. */
    var inside = 0
        private set

    /** The last picture of the screen that was encoded. */
    var drawn = 0L
        private set

    val owed: Boolean get() = given < wanted

    /** [key]: a key frame was asked for, which is made of the old picture when there is no new one. */
    fun next(arrived: Long, now: Long, key: Boolean, paused: Boolean): Next {
        val news = !paused && (arrived > drawn || key && arrived > 0)
        // A 120 Hz screen gives more pictures than were asked for.
        val soon = drawnNanos + between - now
        return when {
            owed && now - owedNanos > STUCK_NANOS -> Next.Stuck
            news && inside <= kept && soon <= 0 -> Next.Draw
            // The encoder may give this one only when another comes, so it is drawn once more.
            owed -> if (now - drawnNanos > NUDGE_NANOS && inside < MOST_INSIDE) Next.Draw else Next.Take
            news -> Next.Rest(soon.coerceAtLeast(0), untilNew = false)
            else -> Next.Rest(LOOK_NANOS, untilNew = !paused)
        }
    }

    /**
     * Notes a picture that goes in, and gives the time to put on it. It comes
     * out with it as the time it was captured, and encoders want it to rise.
     */
    fun draw(arrived: Long, arrivedNanos: Long, now: Long, key: Boolean): Long {
        val new = arrived > drawn
        val time = if (new) arrivedNanos else now
        // Encoders count in microseconds.
        stamp = maxOf(stamp + 1_000, time - time % 1_000)
        if (new || key) {
            if (!owed) owedNanos = now
            wanted = stamp
        }
        drawn = arrived
        drawnNanos = now
        inside++
        return stamp
    }

    /** A picture came out, with the time that was put on it. */
    fun came(stamp: Long, now: Long) {
        given = maxOf(given, stamp)
        inside = (inside - 1).coerceAtLeast(0)
        owedNanos = now
        if (!owed) kept = inside
    }

    internal companion object {
        /** How long a turned phone can go unnoticed. */
        const val LOOK_NANOS = 100_000_000L
        const val NUDGE_NANOS = 60_000_000L
        const val STUCK_NANOS = 1_500_000_000L
        const val MOST_INSIDE = 4
    }
}
