package com.yrfns.phase0

import android.media.MediaCodec
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import java.io.Closeable
import java.util.ArrayDeque

/** Decodes H.264 straight onto [surface] and says when each frame was shown. */
class Video(
    surface: Surface,
    width: Int,
    height: Int,
    private val shown: (frame: Long, atNanos: Long) -> Unit,
    private val failed: (String) -> Unit,
) : Closeable {
    private class Input(val data: ByteArray, val frame: Long, val flags: Int)

    private val thread = HandlerThread("video").apply { start() }
    private val handler = Handler(thread.looper)
    private val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
    private val waiting = ArrayDeque<Input>()
    private val free = ArrayDeque<Int>()

    /** The decoder's name, and whether it promises to answer each frame at once. */
    val description: String

    init {
        val lowLatency = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
            codec.codecInfo.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
                .isFeatureSupported(CodecCapabilities.FEATURE_LowLatency)
        description = "${codec.name}, low-latency mode ${if (lowLatency) "on" else "missing"}"
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        format.setInteger(MediaFormat.KEY_PRIORITY, 0)
        if (lowLatency) format.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
        codec.setCallback(Events(), handler)
        codec.setOnFrameRenderedListener({ _, micros, nanos -> shown(micros / FRAME_MICROS, nanos) }, handler)
        codec.configure(format, surface, null, 0)
        codec.start()
    }

    fun config(data: ByteArray) = queue(Input(data, 0, MediaCodec.BUFFER_FLAG_CODEC_CONFIG))

    fun frame(data: ByteArray, number: Long) = queue(Input(data, number, 0))

    private fun queue(input: Input) {
        handler.post {
            waiting.add(input)
            feed()
        }
    }

    private fun feed() {
        while (waiting.isNotEmpty() && free.isNotEmpty()) {
            val input = waiting.remove()
            val index = free.remove()
            val buffer = codec.getInputBuffer(index) ?: return
            if (input.data.size > buffer.capacity()) return failed("a frame was too big for the decoder")
            buffer.put(input.data)
            codec.queueInputBuffer(index, 0, input.data.size, input.frame * FRAME_MICROS, input.flags)
        }
    }

    private inner class Events : MediaCodec.Callback() {
        override fun onInputBufferAvailable(codec: MediaCodec, index: Int) {
            free.add(index)
            feed()
        }

        override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            codec.releaseOutputBuffer(index, true)
        }

        override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) = failed("the decoder failed: ${e.diagnosticInfo}")

        override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) = Unit
    }

    override fun close() {
        handler.post {
            codec.release()
            thread.quitSafely()
        }
    }

    private companion object {
        /** The decoder only carries this number along; real time doesn't matter to it. */
        const val FRAME_MICROS = 1_000L
    }
}
