package com.yrfns.farhand.host

import android.media.MediaCodec
import android.os.Bundle
import android.view.Surface
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.EncodedPicture
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource
import java.nio.ByteBuffer

/**
 * The screen as encoded pictures. One picture at a time is taken from the
 * screen when [next] asks, encoded and handed over in the encoder's own
 * buffer. It runs in the app and in the helper, which differ in [mirror].
 */
internal class ScreenEncoder(private val request: VideoRequest, private val mirror: Mirror) : VideoSource {
    /** One way to set up an encoder. */
    private data class Attempt(val encoder: String, val size: Size, val plain: Boolean)

    /** An encoder at one size. A turned phone gets a new one. */
    private inner class Running(val choice: EncoderChoice, val attempt: Attempt) : AutoCloseable {
        private val size = attempt.size
        val codec: MediaCodec = MediaCodec.createByCodecName(choice.name)
        private var entry: Surface? = null
        private var opened: GlStage? = null
        val stage: GlStage get() = checkNotNull(opened) { "the encoder never started" }
        val params = VideoParams(request.screen, choice.codec, size.width, size.height, fps)

        val pace = Pace(fps)

        /** It has made a picture, so it can. */
        var works = false
        var headers: ByteArray? = null

        init {
            try {
                codec.configure(choice.format(size, fps, kbps, attempt.plain), null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                val surface = codec.createInputSurface()
                entry = surface
                opened = GlStage(surface, size)
                codec.start()
            } catch (e: Exception) {
                close()
                throw e
            }
        }

        override fun close() {
            try {
                opened?.close()
            } catch (_: IllegalStateException) {
                // It had failed already, or it hangs until the encoder is gone.
            } finally {
                codec.release()
                entry?.release()
            }
        }
    }

    private val fps = request.maxFps.coerceIn(1, 240)
    private var kbps = request.maxKbps.coerceAtLeast(1)
    private var paused = false
    private var keyWanted = false
    private var geometry = mirror.geometry()
    private var lookedNanos = System.nanoTime()
    private var running: Running
    private var held = NONE
    private var scratch = ByteBuffer.allocateDirect(0)
    private var failures = 0

    /** What Android accepted and what then never gave a picture. */
    private val useless = HashSet<Attempt>()

    init {
        running = try {
            start()
        } catch (e: Exception) {
            mirror.close()
            throw e
        }
    }

    override fun params(): VideoParams = running.params

    override fun next(timeoutUs: Long): EncodedPicture? {
        val until = System.nanoTime() + timeoutUs.coerceIn(0, MOST_WAIT_US) * 1_000
        while (true) {
            mirror.check()
            try {
                step(until)?.let { return it }
                if (System.nanoTime() >= until) return null
            } catch (e: IllegalStateException) {
                // MediaCodec's own errors are of this kind too.
                if (running.works) {
                    if (++failures > MOST_FAILURES) throw broken(e)
                } else {
                    HostReport.note("encoder", "${running.attempt}: ${e.message}")
                    useless += running.attempt
                }
                restart()
            }
        }
    }

    /** One look at the encoder and one at the screen. */
    private fun step(until: Long): EncodedPicture? {
        letGo()
        turnWithScreen()
        val now = System.nanoTime()
        val run = running
        val (arrived, arrivedNanos) = run.stage.latest()
        val pace = run.pace
        if (pace.inside > 0) {
            val patience = if (pace.owed) minOf(until - now, STEP_NANOS).coerceAtLeast(0) else 0
            take(run, patience / 1_000)?.let { return it }
        }
        val later = System.nanoTime()
        when (val next = pace.next(arrived, later, keyWanted, paused)) {
            Pace.Next.Draw -> draw(run, arrived, arrivedNanos, later)
            is Pace.Next.Rest ->
                run.stage.await(if (next.untilNew) pace.drawn else Long.MAX_VALUE, minOf(until - later, next.nanos))
            Pace.Next.Take -> Unit
            Pace.Next.Stuck -> error("the encoder gives no pictures")
        }
        return null
    }

    private fun draw(run: Running, arrived: Long, arrivedNanos: Long, now: Long) {
        val key = keyWanted
        keyWanted = false
        if (key) run.codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
        run.stage.draw(run.pace.draw(arrived, arrivedNanos, now, key))
    }

    private fun take(run: Running, timeoutUs: Long): EncodedPicture? {
        val info = MediaCodec.BufferInfo()
        val index = run.codec.dequeueOutputBuffer(info, timeoutUs)
        if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
            val format = run.codec.outputFormat
            run.headers = AnnexB.join((0..2).mapNotNull { format.getByteBuffer("csd-$it") })
        }
        if (index < 0) return null
        held = index
        val buffer = checkNotNull(run.codec.getOutputBuffer(index)) { "the encoder lost a picture" }
        buffer.position(info.offset).limit(info.offset + info.size)
        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
            AnnexB.join(listOf(buffer))?.let { run.headers = it }
            letGo()
            return null
        }
        run.pace.came(info.presentationTimeUs * 1_000, System.nanoTime())
        if (info.size == 0) return null
        failures = 0
        run.works = true
        val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
        val data = if (key) withHeaders(buffer, run) else buffer
        return EncodedPicture(data, key, info.presentationTimeUs * 1_000, System.nanoTime())
    }

    /** A key frame has to be enough to start a decoder with. */
    private fun withHeaders(picture: ByteBuffer, run: Running): ByteBuffer {
        val headers = run.headers
        if (headers == null || AnnexB.hasHeaders(picture, run.choice.codec)) return picture
        val length = headers.size + picture.remaining()
        if (scratch.capacity() < length) scratch = ByteBuffer.allocateDirect(length * 3 / 2)
        scratch.clear()
        scratch.put(headers).put(picture).flip()
        return scratch
    }

    override fun requestKeyFrame() {
        keyWanted = true
    }

    override fun setBitrate(kbps: Int) {
        this.kbps = kbps.coerceAtLeast(1)
        val bits = running.choice.bitrate(this.kbps)
        try {
            running.codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, bits) })
        } catch (_: IllegalStateException) {
            // The encoder has failed. `next` finds out and starts one with this bitrate.
        }
    }

    override fun setPaused(paused: Boolean) {
        this.paused = paused
    }

    override fun close() {
        try {
            running.close()
        } finally {
            mirror.close()
        }
    }

    private fun letGo() {
        if (held != NONE) running.codec.releaseOutputBuffer(held, false)
        held = NONE
    }

    private fun turnWithScreen() {
        val now = System.nanoTime()
        if (now - lookedNanos < Pace.LOOK_NANOS) return
        lookedNanos = now
        val new = mirror.geometry()
        if (new == geometry) return
        geometry = new
        restart()
    }

    private fun restart() {
        held = NONE
        // The first picture of a new encoder is a key frame anyway.
        keyWanted = false
        running.close()
        running = start()
    }

    /** The first encoder that works, at the wanted size or the nearest it can do. */
    private fun start(): Running {
        var last: Exception? = null
        for (choice in EncoderChoice.all(request.codecs)) {
            val box = boxOf(request.fitWidth, request.fitHeight)
            val wanted = fit(geometry.size, box, choice.alignWidth, choice.alignHeight)
            // What an encoder says about sizes is often too modest, so its limits come second.
            val modest = fitSupported(wanted, choice.alignWidth, choice.alignHeight, choice::supports)
            val tries = listOf(wanted to false, wanted to true, modest to false, modest to true)
            for ((size, plain) in tries.distinct()) {
                val attempt = Attempt(choice.name, size ?: continue, plain)
                if (attempt in useless) continue
                try {
                    val new = Running(choice, attempt)
                    try {
                        mirror.show(new.stage.input, size, geometry.dpi)
                    } catch (e: Exception) {
                        new.close()
                        throw e
                    }
                    return new
                } catch (e: BackendException) {
                    throw e
                } catch (e: Exception) {
                    last = e
                }
            }
        }
        // One that was accepted and gave nothing says more than one that was refused after it.
        if (useless.isNotEmpty()) throw broken(IllegalStateException("none of them makes a picture"))
        if (last != null) throw broken(last)
        throw BackendException(
            BackendException.Kind.Unsupported,
            "This phone has no video encoder that the other device can read.",
        )
    }

    private fun broken(cause: Exception) = BackendException(
        BackendException.Kind.Failed,
        "This phone's video encoder failed (${cause.message ?: cause.javaClass.simpleName}). " +
            "Close apps that use the camera or record video, and try again.",
    )

    private companion object {
        const val NONE = -1
        const val STEP_NANOS = 20_000_000L
        const val MOST_FAILURES = 3
        const val MOST_WAIT_US = 5_000_000L
    }
}
