package com.yrfns.farhand.host

import kotlin.math.min
import kotlin.math.roundToInt

internal data class Size(val width: Int, val height: Int)

/** What the default screen is now. `width` and `height` follow its rotation. */
internal data class Geometry(val size: Size, val dpi: Int)

/**
 * The size to encode a screen at: inside [box], never larger than the screen,
 * in the same shape, and in the steps an encoder takes.
 */
internal fun fit(screen: Size, box: Size?, alignWidth: Int, alignHeight: Int): Size {
    val scale = if (box == null) 1.0 else {
        min(1.0, min(box.width.toDouble() / screen.width, box.height.toDouble() / screen.height))
    }
    return Size(
        align(screen.width * scale, alignWidth, box?.width ?: screen.width),
        align(screen.height * scale, alignHeight, box?.height ?: screen.height),
    )
}

/** Smaller and smaller, until [supported] says yes or there is nothing left to try. */
internal fun fitSupported(
    wanted: Size,
    alignWidth: Int,
    alignHeight: Int,
    supported: (Size) -> Boolean,
): Size? {
    var scale = 1.0
    while (scale > 0.1) {
        val box = Size((wanted.width * scale).toInt(), (wanted.height * scale).toInt())
        val size = fit(wanted, box, alignWidth, alignHeight)
        if (supported(size)) return size
        scale -= 0.05
    }
    return null
}

private fun align(exact: Double, step: Int, limit: Int): Int {
    // Encoders say 1 at times, and then fail: colour is stored for 2x2 pixels.
    val by = if (step % 2 == 0) step else step * 2
    val nearest = (exact / by).roundToInt() * by
    return (if (nearest > limit) nearest - by else nearest).coerceAtLeast(by)
}

/** A VideoRequest's `fitWidth` and `fitHeight`, where 0 means "as it is". */
internal fun boxOf(width: Int, height: Int): Size? =
    if (width > 0 && height > 0) Size(width, height) else null
