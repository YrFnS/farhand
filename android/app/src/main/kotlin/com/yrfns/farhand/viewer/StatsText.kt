package com.yrfns.farhand.viewer

import android.content.Context
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Stats
import com.yrfns.farhand.core.VideoParams
import java.util.Locale

/** The numbers over the picture, for whoever wants to know why it is slow. */
fun statsText(context: Context, stats: Stats, params: VideoParams?): String {
    val language = context.resources.configuration.locales[0]
    fun millis(micros: Int) = String.format(language, "%.0f", micros / 1_000f)
    val picture = params?.let { "${it.width}×${it.height} ${it.codec.name.uppercase(Locale.ROOT)}" }.orEmpty()
    return listOf(
        picture,
        context.getString(
            R.string.stats_rate,
            String.format(language, "%.0f", stats.fps),
            String.format(language, "%.1f", stats.kbps / 1_000f),
        ),
        context.getString(R.string.stats_total, millis(stats.glassUs), millis(stats.glassWorstUs)),
        context.getString(R.string.stats_parts, millis(stats.encodeUs), millis(stats.networkUs), millis(stats.roundTripUs)),
        context.getString(if (stats.relayed) R.string.stats_relayed else R.string.stats_direct),
    ).filter { it.isNotEmpty() }.joinToString("\n")
}
