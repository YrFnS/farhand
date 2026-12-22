package com.yrfns.farhand.viewer

import com.yrfns.farhand.core.Codec
import java.nio.ByteBuffer

/**
 * What a decoder has to know before the first picture, taken from the key frame that carries it
 * and in the shape Android wants for `csd-0` and `csd-1`. Many decoders find it in the key frame
 * by themselves, but Android promises only this way. Null when the key frame lacks a part of it.
 */
fun parameterSets(codec: Codec, picture: ByteBuffer): List<ByteBuffer>? {
    val wanted = when (codec) {
        Codec.H264 -> listOf(listOf(H264_SEQUENCE), listOf(H264_PICTURE))
        Codec.Hevc -> listOf(listOf(HEVC_VIDEO, HEVC_SEQUENCE, HEVC_PICTURE))
    }
    val units = mutableMapOf<Int, MutableList<ByteArray>>()
    // They come before the picture itself, so its many bytes needn't be looked at.
    var unit = nextUnit(picture, picture.position())
    while (unit < picture.limit()) {
        val type = unitType(codec, picture.get(unit).toInt())
        if (isPicture(codec, type)) break
        val next = nextUnit(picture, unit)
        if (wanted.any { type in it }) units.getOrPut(type) { mutableListOf() } += bytes(picture, unit, next)
        unit = next
    }
    return wanted.map { types ->
        val parts = types.map { units[it] ?: return null }.flatten()
        ByteBuffer.allocate(parts.sumOf { START.size + it.size }).apply {
            parts.forEach { put(START).put(it) }
            flip()
        }
    }
}

/** Where the unit behind the next start code (00 00 01) begins, or the limit. */
private fun nextUnit(data: ByteBuffer, from: Int): Int {
    var zeros = 0
    for (at in from until data.limit()) {
        when (data.get(at).toInt()) {
            0 -> zeros++
            1 -> if (zeros >= 2) return at + 1 else zeros = 0
            else -> zeros = 0
        }
    }
    return data.limit()
}

/** The unit at `from`, without the start code of the one at `next` and the zeros before that. */
private fun bytes(data: ByteBuffer, from: Int, next: Int): ByteArray {
    var end = next
    if (next < data.limit()) end -= START_LEAST
    // A unit never ends with a zero, so these belong to the next one's start code.
    while (end > from && data.get(end - 1).toInt() == 0) end--
    return ByteArray(end - from) { data.get(from + it) }
}

private fun unitType(codec: Codec, first: Int): Int = when (codec) {
    Codec.H264 -> first and 0x1F
    Codec.Hevc -> first shr 1 and 0x3F
}

private fun isPicture(codec: Codec, type: Int): Boolean = when (codec) {
    Codec.H264 -> type in 1..5
    Codec.Hevc -> type in 0..31
}

private val START = byteArrayOf(0, 0, 0, 1)
private const val START_LEAST = 3
private const val H264_SEQUENCE = 7
private const val H264_PICTURE = 8
private const val HEVC_VIDEO = 32
private const val HEVC_SEQUENCE = 33
private const val HEVC_PICTURE = 34
