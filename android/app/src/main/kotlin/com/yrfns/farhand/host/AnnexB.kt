package com.yrfns.farhand.host

import com.yrfns.farhand.core.Codec
import java.nio.ByteBuffer

/** Just enough about encoded pictures to make each key frame stand alone. */
internal object AnnexB {
    /** True when a decoder could start here: the parameter sets come before the picture. */
    fun hasHeaders(data: ByteBuffer, codec: Codec): Boolean {
        val needed = if (codec == Codec.H264) H264_SETS else HEVC_SETS
        val seen = HashSet<Int>()
        var at = data.position()
        while (true) {
            at = afterStartCode(data, at)
            if (at < 0) return false
            val type = unitType(data.get(at).toInt(), codec)
            if (isPicture(type, codec)) return seen.containsAll(needed)
            seen.add(type)
        }
    }

    /** Joins the encoder's `csd-0`, `csd-1` and so on, or null when they are of no use. */
    fun join(parts: List<ByteBuffer>): ByteArray? {
        if (parts.isEmpty() || parts.any { !startsWithStartCode(it) }) return null
        val all = ByteBuffer.allocate(parts.sumOf { it.remaining() })
        parts.forEach { all.put(it.duplicate()) }
        return all.array()
    }

    fun startsWithStartCode(data: ByteBuffer): Boolean {
        val after = afterStartCode(data, data.position())
        return after >= 0 && after - data.position() <= 4
    }

    /** Where the first unit at or after [from] begins, or -1. */
    private fun afterStartCode(data: ByteBuffer, from: Int): Int {
        var zeros = 0
        for (i in from until data.limit() - 1) {
            when (data.get(i).toInt()) {
                0 -> zeros++
                1 -> if (zeros >= 2) return i + 1 else zeros = 0
                else -> zeros = 0
            }
        }
        return -1
    }

    private fun unitType(first: Int, codec: Codec): Int = when (codec) {
        Codec.H264 -> first and 0x1f
        Codec.Hevc -> (first shr 1) and 0x3f
    }

    private fun isPicture(type: Int, codec: Codec): Boolean = when (codec) {
        Codec.H264 -> type in 1..5
        Codec.Hevc -> type in 0..31
    }

    /** The sequence and picture parameter sets. */
    private val H264_SETS = setOf(7, 8)

    /** The video, sequence and picture parameter sets. */
    private val HEVC_SETS = setOf(32, 33, 34)
}
