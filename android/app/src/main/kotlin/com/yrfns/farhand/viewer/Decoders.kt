package com.yrfns.farhand.viewer

import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaCodecList
import android.media.MediaFormat
import android.view.Display
import com.yrfns.farhand.core.Codec
import kotlin.math.abs
import kotlin.math.roundToInt

/** The decoders of this phone. Looking them up is slow, so it happens once. */
object Decoders {
    private val all: Map<Codec, List<MediaCodecInfo>> by lazy {
        val decoders = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder }
        Codec.entries.associateWith { codec ->
            decoders.filter { info -> info.supportedTypes.any { it.equals(mime(codec), ignoreCase = true) } }
        }
    }

    /** Called ahead of time and off the main thread, so that connecting doesn't wait for it. */
    fun load() {
        all.size
    }

    fun mime(codec: Codec): String = when (codec) {
        Codec.H264 -> MediaFormat.MIMETYPE_VIDEO_AVC
        Codec.Hevc -> MediaFormat.MIMETYPE_VIDEO_HEVC
    }

    /** The decoders for a picture, the best first: in hardware first, then one that answers at once. */
    fun ranked(codec: Codec, width: Int, height: Int): List<MediaCodecInfo> =
        all.getValue(codec).filter { it.fits(codec, width, height) }
            .sortedByDescending { (if (it.isHardwareAccelerated) 2 else 0) + (if (it.lowLatency(codec)) 1 else 0) }

    /** Whether a picture of this size decodes without keeping the processor busy. */
    fun inHardware(width: Int, height: Int) =
        Codec.entries.any { ranked(it, width, height).firstOrNull()?.isHardwareAccelerated == true }

    /** What to ask a host for, the best first. */
    fun order(preferred: List<Codec>, width: Int, height: Int): List<Codec> {
        val picks = Codec.entries.associateWith { ranked(it, width, height).firstOrNull() }
        return codecOrder(
            preferred,
            hardware = picks.filterValues { it?.isHardwareAccelerated == true }.keys,
            software = picks.filterValues { it?.isHardwareAccelerated == false }.keys,
        )
    }

    fun MediaCodecInfo.lowLatency(codec: Codec) =
        getCapabilitiesForType(mime(codec)).isFeatureSupported(CodecCapabilities.FEATURE_LowLatency)

    private fun MediaCodecInfo.fits(codec: Codec, width: Int, height: Int): Boolean {
        val video = getCapabilitiesForType(mime(codec)).videoCapabilities ?: return false
        // Encoders code whole blocks, so an odd size is a matter of cropping, not of support.
        val alignedWidth = roundUp(width, video.widthAlignment)
        val alignedHeight = roundUp(height, video.heightAlignment)
        // Some name their limits only for a picture that lies on its side.
        return video.isSizeSupported(alignedWidth, alignedHeight) || video.isSizeSupported(alignedHeight, alignedWidth)
    }

    private fun roundUp(value: Int, step: Int) = (value + step - 1) / step * step
}

/**
 * What hardware decodes goes first, in the owner's order. Software comes after it, because it is
 * late and warm. H.264 is always in the list: every phone has it.
 */
fun codecOrder(preferred: List<Codec>, hardware: Set<Codec>, software: Set<Codec>): List<Codec> {
    val order = preferred.filter { it in hardware } + preferred.filter { it in software && it !in hardware }
    return order.distinct().ifEmpty { listOf(Codec.H264) }
}

/** What this phone's screen can do at the size it has now. */
fun panelRates(display: Display?): List<Float> {
    val now = display?.mode ?: return listOf(60f)
    return display.supportedModes
        .filter { it.physicalWidth == now.physicalWidth && it.physicalHeight == now.physicalHeight }
        .map { it.refreshRate }.ifEmpty { listOf(now.refreshRate) }
}

/**
 * The refresh rate to ask the panel for: the fastest that shows each picture equally long. A
 * faster panel shows a picture sooner after it is decoded.
 */
fun panelRate(fps: Int, panel: List<Float>): Float =
    panel.filter { it >= fps - 1 && abs(it / fps - (it / fps).roundToInt()) < 0.02f }.maxOrNull() ?: fps.toFloat()
