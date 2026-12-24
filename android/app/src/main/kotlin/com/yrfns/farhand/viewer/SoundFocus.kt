package com.yrfns.farhand.viewer

import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager

/**
 * Who may be heard on this phone. Music stops while the other device's sound plays, and that goes
 * quiet for a call. Android itself makes it lower for the short sounds of a notification.
 */
class SoundFocus(
    private val audio: AudioManager,
    attributes: AudioAttributes,
    private val quiet: (Boolean) -> Unit,
) {
    private val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(attributes)
        // After a call that was there first, the sound comes by itself.
        .setAcceptsDelayedFocusGain(true)
        .setOnAudioFocusChangeListener { change -> isQuiet(change)?.let(quiet) }
        .build()

    /** False while a call or an alarm has the speakers. */
    fun take(): Boolean = audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED

    fun give() {
        audio.abandonAudioFocusRequest(request)
    }
}

/** Null where nothing changes. After another app took over for good, it stays quiet. */
fun isQuiet(change: Int): Boolean? = when (change) {
    AudioManager.AUDIOFOCUS_GAIN -> false
    AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> true
    else -> null
}
