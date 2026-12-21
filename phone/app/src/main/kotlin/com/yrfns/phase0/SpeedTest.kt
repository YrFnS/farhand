package com.yrfns.phase0

import kotlin.random.Random

/**
 * Decides when to tap and turns the answers into numbers. One tap at a time: the next goes out
 * only once the last was seen, so an answer always belongs to one tap. All times are on the
 * phone's own clock, so the two clocks never need to agree.
 */
class SpeedTest(private val send: (Int) -> Unit) {
    private class Tap(val number: Int, val atNanos: Long) {
        var frame = -1L
        var pc: PcTimes? = null
    }

    private var waiting: Tap? = null
    private var count = 0
    private var nextAt = Long.MAX_VALUE
    val total = mutableListOf<Double>()
    val pc = mutableListOf<Double>()
    var missed = 0
        private set

    val done get() = count >= TAPS && waiting == null

    /** The PC sends no answer to taps when it was started with `--look`. */
    val lookOnly get() = total.isEmpty() && missed >= 3

    @Synchronized
    fun start(nowNanos: Long) {
        nextAt = nowNanos + WARM_UP_NANOS
    }

    /** Call this often; it sends a tap when one is due. */
    @Synchronized
    fun tick(nowNanos: Long) {
        waiting?.let {
            if (nowNanos - it.atNanos < PATIENCE_NANOS) return
            missed++
            waiting = null
            nextAt = nowNanos
        }
        if (nowNanos < nextAt || count >= TAPS || lookOnly) return
        count++
        waiting = Tap(count, nowNanos)
        send(count)
    }

    /** The PC marked this frame as the first that shows a tap. */
    @Synchronized
    fun arrived(frame: Long, times: PcTimes) {
        waiting?.takeIf { it.number == times.tap }?.let {
            it.frame = frame
            it.pc = times
        }
    }

    @Synchronized
    fun shown(frame: Long, atNanos: Long) {
        val tap = waiting?.takeIf { it.frame == frame } ?: return
        total += (atNanos - tap.atNanos) / 1e6
        pc += (tap.pc?.encoded ?: 0) / 1e3
        waiting = null
        // Uneven, so the taps don't fall in step with either screen's refresh.
        nextAt = atNanos + Random.nextLong(PAUSE_NANOS, 2 * PAUSE_NANOS)
    }

    companion object {
        const val TAPS = 60
        private const val WARM_UP_NANOS = 4_000_000_000
        private const val PATIENCE_NANOS = 2_000_000_000
        private const val PAUSE_NANOS = 400_000_000L
    }
}
