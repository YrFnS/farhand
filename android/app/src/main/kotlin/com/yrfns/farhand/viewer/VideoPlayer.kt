package com.yrfns.farhand.viewer

import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.Surface
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.viewer.Decoders.lowLatency
import java.nio.ByteBuffer
import kotlin.concurrent.thread
import kotlin.math.max

/**
 * Puts encoded pictures on a surface as soon as they are decoded. Nothing waits in here: a
 * picture that can't go in now is dropped and a key frame asked for, and of several that come
 * out together only the newest is shown.
 *
 * [params] and [picture] come on the core's thread, [attach] and [detach] on the main one.
 */
class VideoPlayer(private val panelRates: List<Float>, private val events: Events) : AutoCloseable {
    /** Called from this player's threads. */
    interface Events {
        fun shown(seq: Long)
        fun keyFrameNeeded()
        /** This phone's decoder for `codec` keeps failing. */
        fun decoderFailed(codec: Codec)
    }

    private val lock = Any()
    private val clock = HandlerThread("shown").apply { start() }
    private var surface: Surface? = null
    private var params: VideoParams? = null
    private var decoder: Decoder? = null
    private var waitForKey = true
    private var askedAt = 0L
    private var failures = 0
    private var goodSince = 0L

    /** What was numbered before the numbers started again, so that a decoder sees them only rise. */
    private var before = 0L
    private var last = -1L

    fun attach(surface: Surface) = synchronized(lock) {
        this.surface = surface
        waitForKey = true
        setRate()
    }

    /** The surface may be gone once this returns, so the decoder must be. */
    fun detach() = synchronized(lock) {
        closeDecoder()
        surface = null
    }

    fun params(new: VideoParams) = synchronized(lock) {
        val old = params
        params = new
        waitForKey = true
        before += last + 1
        last = -1
        if (old?.codec != new.codec || old.width != new.width || old.height != new.height) {
            closeDecoder()
            failures = 0
        }
        setRate()
    }

    fun picture(seq: Long, key: Boolean, data: ByteBuffer) = synchronized(lock) {
        val params = params ?: return
        val surface = surface ?: return
        if (decoder?.broken == true) failed(params.codec)
        if (waitForKey && !key) return askForKey()
        val decoder = decoder ?: open(params, surface) ?: return failed(params.codec)
        last = seq
        if (decoder.feed((before + seq) * STEP_US, key, data)) {
            waitForKey = false
            if (failures > 0 && System.nanoTime() - goodSince > GOOD_NANOS) failures = 0
        } else {
            // The pictures after it build on this one.
            waitForKey = true
            askForKey()
        }
    }

    private fun open(params: VideoParams, surface: Surface): Decoder? {
        val new = try {
            Decoder(params, surface)
        } catch (e: RuntimeException) {
            Log.w(TAG, "no ${params.codec} decoder for ${params.width}x${params.height}: ${e.javaClass.simpleName}")
            null
        }
        decoder = new
        goodSince = System.nanoTime()
        return new
    }

    private fun failed(codec: Codec) {
        closeDecoder()
        waitForKey = true
        failures++
        if (failures == MOST_FAILURES) events.decoderFailed(codec) else askForKey()
    }

    /** Not for each picture: the key frame needs a moment to arrive. */
    private fun askForKey() {
        val now = System.nanoTime()
        if (now - askedAt < ASK_NANOS) return
        askedAt = now
        events.keyFrameNeeded()
    }

    private fun setRate() {
        val surface = surface?.takeIf { it.isValid } ?: return
        val fps = params?.fps?.takeIf { it > 0 } ?: return
        surface.setFrameRate(
            panelRate(fps, panelRates),
            Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE,
            Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS,
        )
    }

    private fun closeDecoder() {
        decoder?.close()
        decoder = null
    }

    override fun close() {
        detach()
        clock.quitSafely()
    }

    private fun onShown(timeUs: Long) {
        val seq = synchronized(lock) { timeUs / STEP_US - before }
        if (seq >= 0) events.shown(seq)
    }

    private inner class Decoder(params: VideoParams, surface: Surface) : AutoCloseable {
        private val codec: MediaCodec
        @Volatile private var closed = false
        @Volatile var broken = false
            private set

        init {
            val info = Decoders.pick(params.codec, params.width, params.height)
                ?: throw IllegalStateException("none fits")
            val plain = MediaFormat.createVideoFormat(Decoders.mime(params.codec), params.width, params.height).apply {
                // Raw 4:2:0 is the most an encoded picture could ever take.
                val raw = params.width.toLong() * params.height * 3 / 2
                setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, raw.coerceIn(1L shl 20, 8L shl 20).toInt())
            }
            val quick = MediaFormat(plain).apply {
                setInteger(MediaFormat.KEY_PRIORITY, 0)
                setInteger(MediaFormat.KEY_OPERATING_RATE, max(params.fps, 120))
                if (info.lowLatency(params.codec)) setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
            }
            // Some decoders refuse hints that others need. Without them it is later but there.
            codec = start(info.name, quick, surface) ?: start(info.name, plain, surface)
                ?: throw IllegalStateException("none starts")
        }

        private val output = thread(name = "pictures") { run() }

        private fun start(name: String, format: MediaFormat, surface: Surface): MediaCodec? {
            val codec = MediaCodec.createByCodecName(name)
            return try {
                codec.configure(format, surface, null, 0)
                codec.setOnFrameRenderedListener({ _, timeUs, _ -> onShown(timeUs) }, Handler(clock.looper))
                codec.start()
                codec
            } catch (e: RuntimeException) {
                Log.w(TAG, "$name refused: ${e.javaClass.simpleName}")
                codec.release()
                null
            }
        }

        fun feed(timeUs: Long, key: Boolean, data: ByteBuffer): Boolean = try {
            val index = codec.dequeueInputBuffer(PATIENCE_US)
            val buffer = if (index >= 0) codec.getInputBuffer(index) else null
            if (buffer == null) false else {
                val size = data.remaining()
                val fits = size <= buffer.capacity()
                if (fits) buffer.put(data)
                val flags = if (key) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0
                codec.queueInputBuffer(index, 0, if (fits) size else 0, timeUs, flags)
                fits
            }
        } catch (e: IllegalStateException) {
            broke(e)
            false
        }

        private fun run() {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DISPLAY)
            val info = MediaCodec.BufferInfo()
            try {
                while (!closed) {
                    var index = codec.dequeueOutputBuffer(info, WAIT_US)
                    if (index < 0) continue
                    while (true) {
                        val newer = codec.dequeueOutputBuffer(info, 0)
                        if (newer < 0) break
                        codec.releaseOutputBuffer(index, false)
                        index = newer
                    }
                    // With a time, Android shows only the last of those that meet one refresh.
                    codec.releaseOutputBuffer(index, System.nanoTime())
                }
            } catch (e: IllegalStateException) {
                if (!closed) broke(e)
            }
        }

        private fun broke(e: IllegalStateException) {
            Log.w(TAG, "the decoder failed: ${(e as? MediaCodec.CodecException)?.diagnosticInfo ?: e.javaClass.simpleName}")
            broken = true
        }

        override fun close() {
            closed = true
            output.join(JOIN_MILLIS)
            try {
                codec.stop()
            } catch (_: IllegalStateException) {
                // It had failed already.
            }
            codec.release()
        }
    }

    private companion object {
        const val TAG = "farhand"
        /** Decoders only carry the time along. Whole milliseconds survive those that round. */
        const val STEP_US = 1_000L
        const val PATIENCE_US = 20_000L
        const val WAIT_US = 20_000L
        const val JOIN_MILLIS = 200L
        const val ASK_NANOS = 300_000_000L
        const val GOOD_NANOS = 10_000_000_000L
        const val MOST_FAILURES = 3
    }
}
