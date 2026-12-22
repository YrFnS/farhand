package com.yrfns.farhand.host

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.content.Context
import android.graphics.Path
import android.os.Handler
import android.os.HandlerThread
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase

/** Touches and types through [TouchService]. */
internal class GestureHand(private val context: Context) : Hand {
    private val thread = HandlerThread("farhand-touch").apply { start() }
    private val handler = Handler(thread.looper)
    private val screen = PhoneScreen(context)
    private val typist = Typist()

    // Used on the thread only.
    private val chain = GestureChain()
    private val wheel = WheelFinger { phase, x, y -> chain.touch(MouseHand.WHEEL, phase, x, y) }
    private val strokes = HashMap<Long, StrokeDescription>()
    private var size = screen.geometry().size
    private var busy = false
    private var closing = false

    override fun finger(id: Int, phase: TouchPhase, x: Float, y: Float) = onThread {
        if (phase == TouchPhase.Down) size = screen.geometry().size
        chain.touch(id, phase, pixel(x, size.width), pixel(y, size.height))
        pump()
    }

    override fun wheel(x: Float, y: Float, dx: Float, dy: Float) = onThread {
        size = screen.geometry().size
        val density = context.resources.displayMetrics.density
        val notch = NOTCH_DP * density
        wheel.turn(pixel(x, size.width), pixel(y, size.height), dx * notch, dy * notch, size, SLOP_DP * density)
        handler.removeCallbacks(rest)
        handler.postDelayed(rest, REST_MILLIS)
        pump()
    }

    private val rest = Runnable {
        wheel.stop()
        pump()
    }

    /** There is no such thing as a mouse to an accessibility gesture. */
    override fun hover(x: Float, y: Float) = Unit
    override fun middle(down: Boolean, x: Float, y: Float) = Unit
    override fun forward(down: Boolean) = Unit

    override fun key(usage: Int, down: Boolean) = typist.key(service(), usage, down)
    override fun text(text: String) = typist.text(service(), text)

    override fun system(key: SystemKey) {
        when (key) {
            SystemKey.Back -> act(AccessibilityService.GLOBAL_ACTION_BACK)
            SystemKey.Home -> act(AccessibilityService.GLOBAL_ACTION_HOME)
            SystemKey.Recents -> act(AccessibilityService.GLOBAL_ACTION_RECENTS)
            SystemKey.Notifications -> act(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS)
            SystemKey.QuickSettings -> act(AccessibilityService.GLOBAL_ACTION_QUICK_SETTINGS)
            SystemKey.Lock -> act(AccessibilityService.GLOBAL_ACTION_LOCK_SCREEN)
            SystemKey.Power ->
                if (Wake.isOn(context)) act(AccessibilityService.GLOBAL_ACTION_LOCK_SCREEN) else Wake.now(context)
            SystemKey.Wake -> Wake.now(context)
            // `PhoneInput` turns the volume itself, and Ctrl+Alt+Del is for Windows.
            SystemKey.VolumeUp, SystemKey.VolumeDown, SystemKey.Mute, SystemKey.SecureAttention -> Unit
        }
    }

    override fun release() {
        TouchService.running?.let(typist::release)
        onThread {
            wheel.stop()
            chain.liftAll()
            pump()
        }
    }

    /** The thread ends once Android has lifted the last finger. */
    override fun close() {
        release()
        onThread {
            closing = true
            handler.postDelayed(thread::quitSafely, LAST_LIFT_MILLIS)
            pump()
        }
    }

    private fun pump() {
        if (busy) return
        val next = chain.step()
        if (next.isEmpty()) {
            if (closing) thread.quitSafely()
            return
        }
        val gesture = GestureDescription.Builder()
        val going = next.any { it.continues }
        for (stroke in next) gesture.addStroke(describe(stroke, going))
        busy = TouchService.running?.dispatchGesture(gesture.build(), ended, handler) ?: false
        if (!busy) {
            HostReport.note("touch", "Android didn't take a gesture")
            lost()
        }
    }

    private fun describe(stroke: GestureChain.Stroke, going: Boolean): StrokeDescription {
        val path = Path().apply {
            moveTo(stroke.fromX, stroke.fromY)
            lineTo(stroke.toX, stroke.toY)
        }
        val before = strokes.remove(stroke.finger)
        // A gesture that goes on must begin with only the fingers that are
        // down already, so a new one joins a moment later.
        val start = if (going && before == null) 1L else 0L
        val length = STROKE_MILLIS - start
        val now = before?.continueStroke(path, start, length, stroke.more)
            ?: StrokeDescription(path, start, length, stroke.more)
        if (stroke.more) strokes[stroke.finger] = now
        return now
    }

    private val ended = object : AccessibilityService.GestureResultCallback() {
        override fun onCompleted(gesture: GestureDescription?) {
            busy = false
            pump()
        }

        override fun onCancelled(gesture: GestureDescription?) {
            busy = false
            lost()
            pump()
        }
    }

    private fun lost() {
        chain.lost()
        strokes.clear()
    }

    private fun act(action: Int) {
        if (!service().performGlobalAction(action)) {
            throw BackendException(BackendException.Kind.Failed, "Android didn't do that now.")
        }
    }

    private fun service(): TouchService = TouchService.running ?: throw noHand()

    /** An exception on this thread would end the whole app. */
    private fun onThread(work: () -> Unit) {
        handler.post {
            try {
                work()
            } catch (e: RuntimeException) {
                HostReport.note("touch", e)
                busy = false
                lost()
            }
        }
    }

    /** Android refuses a gesture that leaves the screen. */
    private fun pixel(place: Float, size: Int): Float = (place * size).coerceIn(0f, size - 1f)

    private companion object {
        /** One picture at 60 Hz. The next piece of a drag waits this long. */
        const val STROKE_MILLIS = 16L
        const val NOTCH_DP = 64f
        const val SLOP_DP = 8f

        /** Longer than Android looks back to see how fast a finger was. */
        const val REST_MILLIS = 150L
        const val LAST_LIFT_MILLIS = 1_000L
    }
}
