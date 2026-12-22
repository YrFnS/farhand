package com.yrfns.farhand.host

import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaCodecInfo.EncoderCapabilities
import android.media.MediaCodecInfo.VideoCapabilities
import android.media.MediaCodecList
import android.media.MediaFormat
import com.yrfns.farhand.core.Codec

/** One of this phone's encoders, and what it says it can do. */
internal class EncoderChoice(
    val codec: Codec,
    val name: String,
    private val video: VideoCapabilities,
    private val encoder: EncoderCapabilities?,
) {
    val alignWidth: Int = video.widthAlignment
    val alignHeight: Int = video.heightAlignment

    fun supports(size: Size): Boolean = video.isSizeSupported(size.width, size.height)

    fun bitrate(kbps: Int): Int =
        video.bitrateRange.clamp((kbps.toLong() * 1_000).coerceIn(1, Int.MAX_VALUE.toLong()).toInt())

    /**
     * What the encoder is asked for. [plain] leaves out all that an encoder
     * may choke on, for the second try.
     */
    fun format(size: Size, fps: Int, kbps: Int, plain: Boolean): MediaFormat {
        val format = MediaFormat.createVideoFormat(mime(codec), size.width, size.height)
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT, CodecCapabilities.COLOR_FormatSurface)
        format.setInteger(MediaFormat.KEY_BIT_RATE, bitrate(kbps))
        format.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        format.setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
        format.setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
        format.setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
        // Key frames come when the viewer asks, never by the clock.
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, if (plain) RARELY_SECONDS else NEVER)
        if (plain) return format
        format.setInteger(MediaFormat.KEY_PRIORITY, 0)
        format.setInteger(MediaFormat.KEY_OPERATING_RATE, fps)
        // One picture in, one out.
        format.setInteger(MediaFormat.KEY_LATENCY, 1)
        format.setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
        format.setInteger(MediaFormat.KEY_PREPEND_HEADER_TO_SYNC_FRAMES, 1)
        if (encoder?.isBitrateModeSupported(EncoderCapabilities.BITRATE_MODE_CBR) == true) {
            format.setInteger(MediaFormat.KEY_BITRATE_MODE, EncoderCapabilities.BITRATE_MODE_CBR)
        }
        return format
    }

    companion object {
        private const val NEVER = -1
        private const val RARELY_SECONDS = 10

        private fun mime(codec: Codec): String = when (codec) {
            Codec.H264 -> MediaFormat.MIMETYPE_VIDEO_AVC
            Codec.Hevc -> MediaFormat.MIMETYPE_VIDEO_HEVC
        }

        /**
         * Encoders in the order to try them: the chip's own in the viewer's
         * order, then Google's in software, which any phone has for H.264.
         */
        fun all(wanted: List<Codec>): List<EncoderChoice> {
            val encoders = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
                .filter { it.isEncoder && !it.isAlias }
            fun of(codec: Codec, hardware: Boolean) = encoders
                .filter { it.isHardwareAccelerated == hardware && it.takesSurface(mime(codec)) }
                .mapNotNull { choice(codec, it) }
            val codecs = wanted.distinct()
            return codecs.flatMap { of(it, hardware = true) } + codecs.flatMap { of(it, hardware = false) }
        }

        /** Null for one that Android lists and then can't describe. The others still work. */
        private fun choice(codec: Codec, info: MediaCodecInfo): EncoderChoice? = try {
            val caps = info.getCapabilitiesForType(mime(codec))
            caps.videoCapabilities?.let { EncoderChoice(codec, info.name, it, caps.encoderCapabilities) }
        } catch (e: RuntimeException) {
            HostReport.note("encoder ${info.name}", e)
            null
        }

        private fun MediaCodecInfo.takesSurface(mime: String): Boolean =
            supportedTypes.any { it.equals(mime, ignoreCase = true) } &&
                CodecCapabilities.COLOR_FormatSurface in getCapabilitiesForType(mime).colorFormats
    }
}
