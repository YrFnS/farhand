package com.yrfns.farhand.viewer

import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The header that Android's Opus decoder wants before the first packet (RFC 7845, section 5.1).
 * The wire has none, because it always means the same. The pre-skip is 0: this sound starts in
 * the middle of something and nothing needs to line up.
 */
fun opusHead(sampleRate: Int, channels: Int): ByteBuffer {
    require(channels in 1..2) { "Opus without a channel table has one or two channels" }
    val head = ByteBuffer.allocate(19).order(ByteOrder.LITTLE_ENDIAN)
    head.put("OpusHead".toByteArray(Charsets.US_ASCII))
    head.put(1)
    head.put(channels.toByte())
    head.putShort(0)
    head.putInt(sampleRate)
    head.putShort(0)
    head.put(0)
    head.flip()
    return head
}

/** Android reads the pre-skip and the pre-roll as nanoseconds in its own byte order. */
fun opusDelay(nanos: Long): ByteBuffer =
    ByteBuffer.allocate(8).order(ByteOrder.nativeOrder()).putLong(nanos).apply { flip() }

/** Keeps the sound with the picture: once it is too far behind, it skips until it caught up. */
class SoundBacklog(sampleRate: Int, limitMillis: Int = 100, resumeMillis: Int = 40) {
    private val limit = sampleRate * limitMillis / 1000L
    private val resume = sampleRate * resumeMillis / 1000L
    private var written = 0L
    private var played = 0L
    private var lastHead = 0L
    private var skipping = false

    val waiting get() = written - played

    /**
     * Whether to play what comes next. `head` is how many frames the speaker has played, as
     * Android counts: in 32 bits, which run over after a day.
     */
    fun take(head: Int): Boolean {
        val now = head.toLong() and 0xFFFF_FFFFL
        played = (played + ((now - lastHead) and 0xFFFF_FFFFL)).coerceAtMost(written)
        lastHead = now
        if (waiting > limit) skipping = true
        if (waiting <= resume) skipping = false
        return !skipping
    }

    fun wrote(frames: Int) {
        written += frames
    }
}
