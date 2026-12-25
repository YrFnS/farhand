package com.yrfns.farhand.viewer

import com.yrfns.farhand.R
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.Settings
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.settings.AppPrefs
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

    /** The owner looks closer than a picture of this phone's size goes. */
    private var closeUp = false

    /** More than the phone's own screen shows would only be work. */
    val fps get() = min(maxFps, ceil(fastest).toInt())

    /** Whether another size is to be asked for, now that the picture is `shown` pixels wide here. */
    fun looksAt(shown: Float, screen: Screen): Boolean {
        val (boxWidth, boxHeight) = fitBox(longSide, shortSide, screen.width, screen.height)
        val small = fitted(screen.width, screen.height, boxWidth, boxHeight).first
        val now = needsAll(closeUp, shown, small, screen.width) && Decoders.inHardware(screen.width, screen.height)
        return (now != closeUp).also { closeUp = now }
    }

    fun request(screen: Screen, fit: Boolean, failed: Set<Codec>): VideoRequest {
        val (width, height) = if (fit && !closeUp) fitBox(longSide, shortSide, screen.width, screen.height) else 0 to 0
        val (seenWidth, seenHeight) = fitted(screen.width, screen.height, width, height)
        val codecs = Decoders.order(preferred, seenWidth, seenHeight)
        return VideoRequest(
            screen = screen.id,
            codecs = (codecs - failed).ifEmpty { Codec.entries - failed },
            fitWidth = width,
            fitHeight = height,
            maxFps = fps,
            maxKbps = maxKbps,
        )
    }

    fun choose(activity: FarhandActivity, prefs: AppPrefs, own: OwnScreen, changed: () -> Unit) {
        fun text(id: Int, vararg with: Any) = activity.getString(id, *with)
        val size = text(if (prefs.fitToPhone) R.string.size_fit else R.string.size_full)
        val menu = listOf(
            0 to "${text(R.string.max_fps)}: ${text(R.string.frames, maxFps)}",
            1 to "${text(R.string.max_rate)}: ${maxKbps / 1_000} ${text(R.string.mbps)}",
            2 to "${text(R.string.size)}: $size",
        ) + listOfNotNull(
            (3 to "${text(R.string.own_screen_text)}: ${text(textName(own.text))}").takeIf { own.available },
        )
        activity.choose(text(R.string.quality), menu, null) { row ->
            when (row) {
                0 -> activity.choose(text(R.string.max_fps), SettingsActivity.FRAME_RATES.map { it to text(R.string.frames, it) }, maxFps) {
                    maxFps = it
                    own.fps = fps
                    changed()
                }
                3 -> activity.choose(text(R.string.own_screen_text), TextSize.entries.map { it to text(textName(it)) }, own.text) {
                    prefs.ownScreenText = it
                    own.text = it
                }
                1 -> activity.choose(text(R.string.max_rate), RATES.map { it * 1_000 to "$it ${text(R.string.mbps)}" }, maxKbps) {
                    maxKbps = it
                    changed()
                }
                else -> activity.choose(
                    text(R.string.size),
                    listOf(true to text(R.string.size_fit), false to text(R.string.size_full)),
                    prefs.fitToPhone,
                ) {
                    prefs.fitToPhone = it
                    changed()
                }
            }
        }
    }

    companion object {
        private val RATES = listOf(2, 5, 10, 20, 30, 50, 80, 120)

        /** For the phone's whole screen, whichever way it is held. */
        fun of(activity: FarhandActivity, settings: Settings, own: OwnScreen): Quality {
            val bounds = activity.windowManager.maximumWindowMetrics.bounds
            val sides = listOf(bounds.width(), bounds.height()).sorted()
            val quality = Quality(settings, longSide = sides[1], shortSide = sides[0], fastest = panelRates(activity.display).max())
            own.fps = quality.fps
            return quality
        }
    }
}

private fun textName(size: TextSize) = when (size) {
    TextSize.Small -> R.string.text_small
    TextSize.Medium -> R.string.text_medium
    TextSize.Large -> R.string.text_large
}

/** The phone's screen held the way that shows the most of a picture of this shape. */
fun fitBox(longSide: Int, shortSide: Int, width: Int, height: Int): Pair<Int, Int> =
    if (width >= height) longSide to shortSide else shortSide to longSide

/**
 * Whether a picture that is `shown` pixels wide needs the `whole` screen's own, because one of the
 * `small` width would be stretched. It takes less to stay than to begin, so that a finger on the
 * edge between the two doesn't start the picture over and over.
 */
fun needsAll(already: Boolean, shown: Float, small: Int, whole: Int): Boolean =
    small < whole && shown > small * if (already) 1.02f else 1.1f

/** The size a picture gets in a box, which never makes it larger. No box has a side of 0. */
fun fitted(width: Int, height: Int, boxWidth: Int, boxHeight: Int): Pair<Int, Int> {
    if (boxWidth <= 0 || boxHeight <= 0 || width <= 0 || height <= 0) return width to height
    val scale = min(1f, min(boxWidth.toFloat() / width, boxHeight.toFloat() / height))
    return max(1, (width * scale).toInt()) to max(1, (height * scale).toInt())
}
