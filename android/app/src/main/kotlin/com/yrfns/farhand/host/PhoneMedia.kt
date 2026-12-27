package com.yrfns.farhand.host

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.EncodedPicture
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource
import com.yrfns.farhand.helper.Channel
import com.yrfns.farhand.helper.HelperLink
import com.yrfns.farhand.helper.RemoteAudio
import com.yrfns.farhand.helper.RemoteVideo

/**
 * The screen from the helper, or from Android's own sharing when the helper
 * isn't there. When the helper dies in the middle, the other takes over: the
 * viewer sees new parameters and a key frame, as when the phone turns.
 */
internal class PhoneVideo(
    private val context: Context,
    private val request: VideoRequest,
    private val link: HelperLink,
) : VideoSource {
    private var fromHelper = false
    private var kbps = request.maxKbps
    private var paused = false
    private var source: VideoSource = open()

    override fun params(): VideoParams = source.params()

    override fun next(timeoutUs: Long): EncodedPicture? = try {
        source.next(timeoutUs)
    } catch (e: BackendException) {
        if (!fromHelper) throw e
        HostReport.note("the helper's screen", e)
        source.close()
        fromHelper = false
        source = shared()
        source.setBitrate(kbps)
        source.setPaused(paused)
        source.next(timeoutUs)
    }

    /** What the helper can't take is no matter here: `next` finds it gone. */
    private fun ask(work: () -> Unit) {
        try {
            work()
        } catch (e: BackendException) {
            if (!fromHelper) throw e
        }
    }

    override fun requestKeyFrame() = ask { source.requestKeyFrame() }

    override fun setBitrate(kbps: Int) {
        this.kbps = kbps
        ask { source.setBitrate(kbps) }
    }

    override fun setPaused(paused: Boolean) {
        this.paused = paused
        ask { source.setPaused(paused) }
    }

    override fun close() = source.close()

    private fun open(): VideoSource {
        val wire = link.connect(Channel.Video) ?: return shared()
        return try {
            RemoteVideo(wire, request).also { fromHelper = true }
        } catch (e: BackendException) {
            HostReport.note("the helper's screen", e)
            wire.close()
            shared()
        }
    }

    private fun shared(): VideoSource = ScreenEncoder(request, ProjectionMirror(context))
}

/** This phone's sound, in the same two ways. */
internal object PhoneSound {
    fun allowed(context: Context): Boolean =
        context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("MissingPermission") // [allowed] checks it, where lint doesn't look.
    fun open(context: Context, link: HelperLink): AudioSource {
        link.connect(Channel.Audio)?.let { wire ->
            try {
                return RemoteAudio(wire)
            } catch (e: BackendException) {
                HostReport.note("the helper's sound", e)
                wire.close()
            }
        }
        if (!allowed(context)) {
            throw BackendException(
                BackendException.Kind.NotAllowed,
                "This phone doesn't share its sound yet. On the phone, open farhand and tap \"Allow sound\". " +
                    "It takes what the phone plays, not the microphone.",
            )
        }
        val projection = Projection.of(context)
        val share = projection.acquire()
        try {
            val heard = AudioPlaybackCaptureConfiguration.Builder(share.projection)
                .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                .addMatchingUsage(AudioAttributes.USAGE_GAME)
                .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                .build()
            val record = AudioRecord.Builder()
                .setAudioFormat(SoundEncoder.FORMAT)
                .setBufferSizeInBytes(SoundEncoder.bufferBytes())
                .setAudioPlaybackCaptureConfig(heard)
                .build()
            return SoundEncoder(record) { projection.release(share) }
        } catch (e: RuntimeException) {
            projection.release(share)
            throw BackendException(BackendException.Kind.Failed, "Android can't share the sound now (${e.message}).")
        }
    }
}
