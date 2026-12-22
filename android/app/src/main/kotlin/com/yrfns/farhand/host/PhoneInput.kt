package com.yrfns.farhand.host

import android.content.Context
import android.media.AudioManager
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.InputSink
import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.helper.HelperHand
import com.yrfns.farhand.helper.HelperLink

internal fun noHand() = BackendException(
    BackendException.Kind.NotAllowed,
    "The phone doesn't let farhand touch the screen. Turn on farhand in its accessibility settings, " +
        "or run farhand's setup from a PC.",
)

/**
 * Hands on this phone, by whichever [Hand] works now. The helper is preferred,
 * and joins or leaves in the middle of a session without the viewer noticing.
 */
internal class PhoneInput(private val context: Context, private val link: HelperLink) : InputSink {
    private val thread = HandlerThread("farhand-mouse").apply { start() }
    private val handler = Handler(thread.looper)
    private val screen = PhoneScreen(context)
    private val sound = context.getSystemService(AudioManager::class.java)
    private val typist = Typist()
    private val lock = Any()
    private var hand: Hand? = null
    private var closed = false

    /** When the helper may be tried again after it didn't give a hand. Each try takes a while. */
    private var helperAt = 0L
    private val mouse = MouseHand(::ready, { screen.geometry().size }, SystemClock::uptimeMillis) { millis, job ->
        handler.postDelayed({ quietly { act(job) } }, millis)
    }

    init {
        try {
            synchronized(lock) { choose() }
        } catch (e: BackendException) {
            thread.quitSafely()
            throw e
        }
    }

    override fun pointerTo(screen: Int, x: Float, y: Float) = act { mouse.moveTo(sane(x), sane(y)) }
    override fun pointerBy(dx: Float, dy: Float) = act { mouse.moveBy(sane(dx), sane(dy)) }
    override fun button(button: PointerButton, down: Boolean) = act { mouse.button(button, down) }
    override fun scroll(dx: Float, dy: Float) =
        act { mouse.wheel(notches(dx), notches(dy)) }

    override fun touch(id: Int, phase: TouchPhase, screen: Int, x: Float, y: Float) =
        act { ready().finger(id, phase, sane(x).coerceIn(0f, 1f), sane(y).coerceIn(0f, 1f)) }

    override fun key(usage: Int, down: Boolean) = act { ready().key(usage, down) }

    /** The service types in any language. The helper has to use the clipboard for most. */
    override fun text(text: String) = act { if (!typist.commit(text)) ready().text(text) }

    override fun system(key: SystemKey) = when (key) {
        SystemKey.VolumeUp -> turn(key, AudioManager.ADJUST_RAISE)
        SystemKey.VolumeDown -> turn(key, AudioManager.ADJUST_LOWER)
        SystemKey.Mute -> turn(key, AudioManager.ADJUST_TOGGLE_MUTE)
        SystemKey.Back, SystemKey.Home, SystemKey.Recents, SystemKey.Notifications, SystemKey.QuickSettings,
        SystemKey.Power, SystemKey.Wake, SystemKey.Lock, SystemKey.SecureAttention,
        -> act { ready().system(key) }
    }

    /** Android 17 ignores an app in the background here and doesn't say so, but not the helper's key. */
    private fun turn(key: SystemKey, direction: Int) {
        if (synchronized(lock) { hand is HelperHand }) return act { ready().system(key) }
        try {
            val playing = AudioManager.USE_DEFAULT_STREAM_TYPE
            sound.adjustSuggestedStreamVolume(direction, playing, AudioManager.FLAG_SHOW_UI)
        } catch (_: SecurityException) {
            throw BackendException(
                BackendException.Kind.NotAllowed,
                "Do not disturb is on, and keeps the volume as it is.",
            )
        }
    }

    override fun releaseAll() = quietly {
        synchronized(lock) {
            mouse.forget()
            hand?.release()
        }
    }

    override fun close() {
        synchronized(lock) {
            if (closed) return
            closed = true
            drop()
        }
        thread.quitSafely()
    }

    /** Does it once more by the other way when this one has just gone. */
    private fun act(work: () -> Unit): Unit = synchronized(lock) {
        if (closed) return
        choose()
        try {
            work()
        } catch (e: BackendException) {
            if (e.kind != BackendException.Kind.Lost) throw e
            drop()
            choose()
            work()
        }
    }

    private fun ready(): Hand = hand ?: throw noHand()

    /** A drag that is going on when the helper comes up or dies ends there. */
    private fun choose() {
        val now = hand
        if (now != null && now is HelperHand == link.alive) return
        val better = helper()
        if (better == null && now is GestureHand) return
        drop()
        hand = better ?: if (TouchService.running != null) GestureHand(context) else throw noHand()
    }

    private fun helper(): HelperHand? {
        if (!link.alive || SystemClock.uptimeMillis() < helperAt) return null
        val found = HelperHand.open(link)
        if (found == null) helperAt = SystemClock.uptimeMillis() + HELPER_AGAIN_MILLIS
        return found
    }

    /** The numbers come from another device, and Android ends an app that touches at "not a number". */
    private fun sane(value: Float): Float = if (value.isNaN() || value.isInfinite()) 0f else value

    private fun notches(value: Float): Float = sane(value).coerceIn(-MOST_NOTCHES, MOST_NOTCHES)

    private fun drop() {
        val old = hand ?: return
        hand = null
        mouse.forget()
        quietly { old.release() }
        quietly { old.close() }
    }

    private inline fun quietly(work: () -> Unit) {
        try {
            work()
        } catch (_: BackendException) {
            // Nobody is left to tell, and there is nothing more to let go of.
        }
    }

    private companion object {
        /** In one event. */
        const val MOST_NOTCHES = 40f
        const val HELPER_AGAIN_MILLIS = 5_000L
    }
}
