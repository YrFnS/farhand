package com.yrfns.farhand.host

import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaFormat
import com.yrfns.farhand.core.AudioParams
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.EncodedSound
import java.io.IOException
import java.nio.ByteBuffer

/**
 * What [record] hears, as Opus packets of 20 ms. It runs in the app and in the
 * helper, which differ in where the sound comes from. [done] is called when
 * it is closed.
 */
internal class SoundEncoder(private val record: AudioRecord, private val done: () -> Unit = {}) : AudioSource {
    private val codec = try {
        MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_OPUS)
    } catch (e: IOException) {
        record.release()
        done()
        throw broken(e)
    }
    private val piece = ByteBuffer.allocateDirect(PIECE_BYTES)
    private val quiet = Quiet()
    private var fedNanos = 0L
    private var samples = 0L
    private var held = NONE
    private var closed = false

    init {
        try {
            val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_OPUS, RATE, CHANNELS)
            format.setInteger(MediaFormat.KEY_BIT_RATE, BITS_PER_SECOND)
            format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, PIECE_BYTES)
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            record.startRecording()
            check(record.recordingState == AudioRecord.RECORDSTATE_RECORDING) { "another app holds the sound" }
        } catch (e: RuntimeException) {
            close()
            throw broken(e)
        }
    }

    override fun params() = AudioParams(RATE, CHANNELS, PACKET_US)

    override fun next(timeoutUs: Long): EncodedSound? {
        val until = System.nanoTime() + timeoutUs.coerceIn(0, MOST_WAIT_US) * 1_000
        try {
            letGo()
            while (true) {
                packet()?.let { return it }
                if (hear()) continue
                val rest = until - System.nanoTime()
                if (rest <= 0) return null
                Thread.sleep(minOf(rest / 1_000_000, LOOK_MILLIS).coerceAtLeast(1))
            }
        } catch (e: IllegalStateException) {
            throw broken(e)
        }
    }

    /** Takes what was recorded, and gives a full piece to the encoder. False when there is no more now. */
    private fun hear(): Boolean {
        val room = piece.remaining()
        val got = record.read(piece.slice(), room, AudioRecord.READ_NON_BLOCKING)
        if (got < 0) {
            throw BackendException(BackendException.Kind.Lost, "Android stopped sharing the sound (code $got).")
        }
        // `read` leaves the position alone.
        piece.position(piece.position() + got)
        if (piece.hasRemaining()) return false
        piece.flip()
        if (!quiet.skip(piece)) feed()
        piece.clear()
        return true
    }

    private fun feed() {
        val index = codec.dequeueInputBuffer(FULL_WAIT_US)
        // Late sound is dropped here, before it is encoded.
        if (index < 0) return
        checkNotNull(codec.getInputBuffer(index)) { "the sound encoder lost a buffer" }.put(piece)
        codec.queueInputBuffer(index, 0, PIECE_BYTES, samples * 1_000_000 / RATE, 0)
        samples += PIECE_BYTES / FRAME_BYTES
        fedNanos = System.nanoTime() - PACKET_US * 1_000L
    }

    private fun packet(): EncodedSound? {
        val info = MediaCodec.BufferInfo()
        val index = codec.dequeueOutputBuffer(info, 0)
        if (index < 0) return null
        held = index
        // What Opus calls its header describes a file. The stream does without.
        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0 || info.size == 0) {
            letGo()
            return null
        }
        val data = checkNotNull(codec.getOutputBuffer(index)) { "the sound encoder lost a packet" }
        data.position(info.offset).limit(info.offset + info.size)
        // Android's encoder makes up its own times, so ours is the last piece's.
        return EncodedSound(data, fedNanos)
    }

    private fun letGo() {
        if (held != NONE) codec.releaseOutputBuffer(held, false)
        held = NONE
    }

    override fun close() {
        if (closed) return
        closed = true
        codec.release()
        record.release()
        done()
    }

    internal companion object {
        const val RATE = 48_000
        const val CHANNELS = 2
        const val PACKET_US = 20_000
        const val FRAME_BYTES = CHANNELS * 2
        const val PIECE_BYTES = RATE / 1_000 * (PACKET_US / 1_000) * FRAME_BYTES
        private const val BITS_PER_SECOND = 128_000
        private const val NONE = -1
        private const val LOOK_MILLIS = 5L
        private const val FULL_WAIT_US = 10_000L
        private const val MOST_WAIT_US = 5_000_000L

        val FORMAT: AudioFormat = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()

        private fun broken(cause: Exception) = BackendException(
            BackendException.Kind.Failed,
            "This phone can't share its sound now (${cause.message ?: cause.javaClass.simpleName}).",
        )

        /** Room for a hiccup. It doesn't make the sound later. */
        fun bufferBytes(): Int = maxOf(
            AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_STEREO, AudioFormat.ENCODING_PCM_16BIT),
            PIECE_BYTES * 8,
        )
    }
}

/** Says when sound can be left out because there has been none for a while. */
internal class Quiet {
    private var pieces = 0

    fun skip(piece: ByteBuffer): Boolean {
        val silent = (piece.position() until piece.limit() - 1 step 2).all { piece.getShort(it) == 0.toShort() }
        pieces = if (silent) (pieces + 1).coerceAtMost(ENOUGH + 1) else 0
        return pieces > ENOUGH
    }

    internal companion object {
        /** Half a second, so that a pause between two notes is no gap. */
        const val ENOUGH = 25
    }
}
