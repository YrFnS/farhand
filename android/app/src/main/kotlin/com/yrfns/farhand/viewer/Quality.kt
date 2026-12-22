package com.yrfns.farhand.viewer

import com.yrfns.farhand.R
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.Settings
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.settings.SettingsActivity
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.choose
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

/** How good the picture may be in this session. It starts with what the settings say. */
class Quality(settings: Settings, private val longSide: Int, private val shortSide: Int, private val fastest: Float) {
    private val preferred = settings.codecs
    var maxFps = settings.maxFps
    var maxKbps = settings.maxKbps

    fun request(screen: Screen, fit: Boolean, failed: Set<Codec>): VideoRequest {
        val (width, height) = if (fit) fitBox(longSide, shortSide, screen.width, screen.height) else 0 to 0
        val (seenWidth, seenHeight) = fitted(screen.width, screen.height, width, height)
        val codecs = Decoders.order(preferred, seenWidth, seenHeight)
        return VideoRequest(
            screen = screen.id,
            codecs = (codecs - failed).ifEmpty { Codec.entries - failed },
            fitWidth = width,
            fitHeight = height,
            // More than the phone's own screen shows would only be work.
            maxFps = min(maxFps, ceil(fastest).toInt()),
            maxKbps = maxKbps,
        )
    }

    fun choose(activity: FarhandActivity, fit: Boolean, setFit: (Boolean) -> Unit, changed: () -> Unit) {
        fun text(id: Int, vararg with: Any) = activity.getString(id, *with)
        val size = text(if (fit) R.string.size_fit else R.string.size_full)
        val menu = listOf(
            0 to "${text(R.string.max_fps)}: ${text(R.string.frames, maxFps)}",
            1 to "${text(R.string.max_rate)}: ${maxKbps / 1_000} ${text(R.string.mbps)}",
            2 to "${text(R.string.size)}: $size",
        )
        activity.choose(text(R.string.quality), menu, null) { row ->
            when (row) {
                0 -> activity.choose(text(R.string.max_fps), SettingsActivity.FRAME_RATES.map { it to text(R.string.frames, it) }, maxFps) {
                    maxFps = it
                    changed()
                }
                1 -> activity.choose(text(R.string.max_rate), RATES.map { it * 1_000 to "$it ${text(R.string.mbps)}" }, maxKbps) {
                    maxKbps = it
                    changed()
                }
                else -> activity.choose(
                    text(R.string.size),
                    listOf(true to text(R.string.size_fit), false to text(R.string.size_full)),
                    fit,
                ) {
                    setFit(it)
                    changed()
                }
            }
        }
    }

    private companion object {
        val RATES = listOf(2, 5, 10, 20, 30, 50, 80, 120)
    }
}

/** The phone's screen held the way that shows the most of a picture of this shape. */
fun fitBox(longSide: Int, shortSide: Int, width: Int, height: Int): Pair<Int, Int> =
    if (width >= height) longSide to shortSide else shortSide to longSide

/** The size a picture gets in a box, which never makes it larger. No box has a side of 0. */
fun fitted(width: Int, height: Int, boxWidth: Int, boxHeight: Int): Pair<Int, Int> {
    if (boxWidth <= 0 || boxHeight <= 0 || width <= 0 || height <= 0) return width to height
    val scale = min(1f, min(boxWidth.toFloat() / width, boxHeight.toFloat() / height))
    return max(1, (width * scale).toInt()) to max(1, (height * scale).toInt())
}
