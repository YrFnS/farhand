package com.yrfns.farhand.viewer

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.media.MediaCodec
import android.media.MediaFormat
import android.util.Log
import com.yrfns.farhand.core.AudioParams
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.max

/** Decodes and plays the other device's sound. Any thread may call, one at a time gets in. */
class SoundPlayer(audio: AudioManager) : AutoCloseable {
    private val focus = SoundFocus(audio, ATTRIBUTES, ::quiet)
    private var silent = false
    private var codec: MediaCodec? = null
    private var track: AudioTrack? = null
    private var backlog = SoundBacklog(48_000)
    private var channels = 2
    private val info = MediaCodec.BufferInfo()

    @Synchronized
    fun params(params: AudioParams) {
        close()
        channels = params.channels
        backlog = SoundBacklog(params.sampleRate)
        try {
            silent = !focus.take()
            track = speaker(params).also { if (silent) it.setVolume(0f) }
            codec = decoder(params)
        } catch (e: IOException) {
            gaveUp(e)
        } catch (e: RuntimeException) {
            gaveUp(e)
        }
    }

    private fun decoder(params: AudioParams): MediaCodec {
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_OPUS, params.sampleRate, params.channels)
        format.setByteBuffer("csd-0", opusHead(params.sampleRate, params.channels))
        format.setByteBuffer("csd-1", opusDelay(0))
        format.setByteBuffer("csd-2", opusDelay(0))
        val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_AUDIO_OPUS)
        // Kept at once, so that a failure below still releases it.
        this.codec = codec
        codec.configure(format, null, null, 0)
        codec.start()
        return codec
    }

    private fun speaker(params: AudioParams): AudioTrack {
        val mask = if (params.channels == 1) AudioFormat.CHANNEL_OUT_MONO else AudioFormat.CHANNEL_OUT_STEREO
        val least = AudioTrack.getMinBufferSize(params.sampleRate, mask, AudioFormat.ENCODING_PCM_16BIT)
        val room = params.sampleRate * params.channels * 2 * ROOM_MILLIS / 1_000
        val track = AudioTrack.Builder()
            .setAudioAttributes(ATTRIBUTES)
            .setAudioFormat(
                AudioFormat.Builder()
                    .setSampleRate(params.sampleRate)
                    .setChannelMask(mask)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .build(),
            )
            .setTransferMode(AudioTrack.MODE_STREAM)
            .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
            .setBufferSizeInBytes(max(least, room))
            .build()
        // Otherwise Android first fills the whole buffer.
        track.setStartThresholdInFrames(max(1, params.sampleRate * START_MILLIS / 1_000))
        track.play()
        return track
    }

    /** The sound goes on unheard, so that it is in step when it comes back. */
    @Synchronized
    private fun quiet(quiet: Boolean) {
        silent = quiet
        track?.setVolume(if (quiet) 0f else 1f)
    }

    @Synchronized
    fun packet(data: ByteBuffer) {
        val codec = codec ?: return
        try {
            val index = codec.dequeueInputBuffer(PATIENCE_US)
            if (index >= 0) {
                val buffer = codec.getInputBuffer(index)
                val size = data.remaining()
                val fits = buffer != null && size <= buffer.capacity()
                if (fits) buffer?.put(data)
                codec.queueInputBuffer(index, 0, if (fits) size else 0, 0, 0)
            }
            var output = codec.dequeueOutputBuffer(info, PATIENCE_US)
            while (output >= 0) {
                codec.getOutputBuffer(output)?.let(::play)
                codec.releaseOutputBuffer(output, false)
                output = codec.dequeueOutputBuffer(info, 0)
            }
        } catch (e: IllegalStateException) {
            gaveUp(e)
        }
    }

    private fun play(sound: ByteBuffer) {
        val track = track ?: return
        if (!backlog.take(track.playbackHeadPosition)) return
        sound.position(info.offset).limit(info.offset + info.size)
        val written = track.write(sound, info.size, AudioTrack.WRITE_NON_BLOCKING)
        if (written > 0) backlog.wrote(written / (2 * channels))
    }

    private fun gaveUp(e: Exception) {
        Log.w("farhand", "no sound: ${e.javaClass.simpleName}")
        close()
    }

    @Synchronized
    override fun close() {
        try {
            codec?.stop()
        } catch (_: IllegalStateException) {
            // It had failed already.
        }
        codec?.release()
        codec = null
        track?.release()
        track = null
        focus.give()
    }

    private companion object {
        val ATTRIBUTES: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
            .build()

        /** Room for what may wait at most, and a little more. */
        const val ROOM_MILLIS = 140
        const val START_MILLIS = 20
        const val PATIENCE_US = 5_000L
    }
}
