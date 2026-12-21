package com.yrfns.farhand.input

import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.TouchPhase
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max

// Fingers on the glass turned into what they mean. Nothing here knows Android, so all of it runs
// in the checks. Places are in the view's pixels and times in milliseconds.

enum class TouchMode { Direct, Trackpad, Touch }

class Finger(val id: Int, val x: Float, val y: Float)

/** `fingers` still holds the finger `changed` that an `Up` is about. */
class Touches(
    val phase: TouchPhase,
    val time: Long,
    val changed: Int,
    val fingers: List<Finger>,
)

/** What a gesture does. The first group goes to the other device, the rest stays on this phone. */
interface Hands {
    fun pointerTo(x: Float, y: Float)
    fun pointerBy(dx: Float, dy: Float)
    fun button(button: PointerButton, down: Boolean)
    /** In notches of a wheel. Positive is right and down. */
    fun scroll(dx: Float, dy: Float)
    fun touch(id: Int, phase: TouchPhase, x: Float, y: Float)
    fun switchScreen(step: Int)

    /** Whether the picture is under this place. */
    fun holds(x: Float, y: Float): Boolean
    val zoomed: Boolean
    fun zoom(factor: Float, x: Float, y: Float)
    fun pan(dx: Float, dy: Float)
    fun resetView()
    /** A long press was taken. */
    fun feel()
}

/** Distances in pixels, times in milliseconds. */
class GestureSizes(density: Float, val pointerSpeed: Float = 1f, val reverseScroll: Boolean = false) {
    val density = max(0.5f, density)
    val slop = 8 * this.density
    val notch = 36 * this.density
    val swipe = 56 * this.density
    /** A second tap this near the first is a double click in one place. */
    val sameSpot = 28 * this.density
    val longPress = 450L
    val tap = 250L
    val doubleTap = 300L
    /** How long a button stays down after a tap, waiting for a drag. */
    val tapDrag = 180L
    /** A drag starts no sooner, so that a pinch with uneven fingers isn't one. */
    val settle = 70L
}

interface TouchReader {
    fun touch(touches: Touches)
    /** When [timeUp] wants to be called, or null. */
    val alarm: Long?
    fun timeUp(now: Long)
    /** Lets go of everything, whatever the fingers do. */
    fun stop()
}

/** Two fingers: scroll when they go together, zoom and move the view when they spread. */
internal class PairReader(private val sizes: GestureSizes, private val hands: Hands) {
    private enum class Kind { Open, Scroll, Zoom }

    private var kind = Kind.Open
    private var startTime = 0L
    private var startX = 0f
    private var startY = 0f
    private var startSpan = 0f
    private var x = 0f
    private var y = 0f
    private var span = 0f

    fun start(a: Finger, b: Finger, time: Long) {
        kind = Kind.Open
        startTime = time
        read(a, b)
        startX = x
        startY = y
        startSpan = span
    }

    fun move(a: Finger, b: Finger, aim: Boolean) {
        val lastX = x
        val lastY = y
        val lastSpan = span
        read(a, b)
        when (kind) {
            Kind.Open -> decide(aim)
            Kind.Scroll -> {
                val way = if (sizes.reverseScroll) 1 else -1
                hands.scroll(way * (x - lastX) / sizes.notch, way * (y - lastY) / sizes.notch)
            }
            Kind.Zoom -> {
                hands.pan(x - lastX, y - lastY)
                if (lastSpan > 0) hands.zoom(span / lastSpan, x, y)
            }
        }
    }

    private fun decide(aim: Boolean) {
        val gone = hypot(x - startX, y - startY)
        val spread = abs(span - startSpan)
        if (max(gone, spread) < sizes.slop) return
        kind = if (spread > gone) Kind.Zoom else Kind.Scroll
        // The wheel turns what the pointer is on.
        if (kind == Kind.Scroll && aim) hands.pointerTo(startX, startY)
    }

    fun wasTap(time: Long) = kind == Kind.Open && time - startTime <= sizes.tap

    private fun read(a: Finger, b: Finger) {
        x = (a.x + b.x) / 2
        y = (a.y + b.y) / 2
        span = hypot(a.x - b.x, a.y - b.y)
    }
}

/** What the two pointer modes share: which fingers count, and gestures of two and three. */
abstract class PointerReader(
    protected val sizes: GestureSizes,
    protected val hands: Hands,
    private val aimScroll: Boolean,
) : TouchReader {
    /** `Over` waits until every finger is up. */
    private enum class Stage { None, One, Two, Three, Over }

    private var stage = Stage.None
    private var first = 0
    private var second = 0
    private val pair = PairReader(sizes, hands)
    private var lastPairTap: Long? = null
    private var pairAgain = false
    private var swipeFrom = 0f

    protected abstract fun oneDown(finger: Finger, time: Long)
    protected abstract fun oneMove(finger: Finger, time: Long)
    protected abstract fun oneUp(finger: Finger, time: Long)
    /** Another finger came or the touch was taken away. True unless a drag goes on. */
    protected abstract fun oneYields(time: Long): Boolean
    protected abstract fun oneCancel()
    protected abstract fun pairTap(time: Long)
    /** Two fingers landed again so soon that the pair tap before may be half of a double tap. */
    protected abstract fun pairTapWasHalf()

    override fun touch(touches: Touches) {
        when (touches.phase) {
            TouchPhase.Down -> down(touches)
            TouchPhase.Move -> move(touches)
            TouchPhase.Up -> up(touches)
            TouchPhase.Cancel -> {
                if (stage == Stage.One) oneCancel()
                stage = Stage.None
            }
        }
    }

    override fun stop() {
        oneCancel()
        stage = Stage.None
        lastPairTap = null
    }

    private fun down(touches: Touches) {
        val finger = touches.finger(touches.changed) ?: return
        when (stage) {
            Stage.None -> {
                stage = Stage.One
                first = finger.id
                oneDown(finger, touches.time)
            }
            Stage.One -> if (oneYields(touches.time)) {
                stage = Stage.Two
                second = finger.id
                pairAgain = lastPairTap?.let { touches.time - it <= sizes.doubleTap } == true
                if (pairAgain) pairTapWasHalf()
                pair.start(touches.finger(first) ?: finger, finger, touches.time)
            }
            Stage.Two -> {
                stage = Stage.Three
                swipeFrom = touches.middle()
            }
            Stage.Three -> stage = Stage.Over
            Stage.Over -> Unit
        }
    }

    private fun move(touches: Touches) {
        when (stage) {
            Stage.One -> touches.finger(first)?.let { oneMove(it, touches.time) }
            Stage.Two -> {
                val a = touches.finger(first) ?: return
                val b = touches.finger(second) ?: return
                pair.move(a, b, aimScroll)
            }
            Stage.Three -> {
                val gone = touches.middle() - swipeFrom
                if (abs(gone) < sizes.swipe) return
                stage = Stage.Over
                hands.switchScreen(if (gone < 0) 1 else -1)
            }
            Stage.None, Stage.Over -> Unit
        }
    }

    private fun up(touches: Touches) {
        val last = touches.fingers.size <= 1
        when (stage) {
            Stage.One -> if (touches.changed == first) {
                stage = Stage.Over
                touches.finger(first)?.let { oneUp(it, touches.time) }
            }
            Stage.Two -> {
                stage = Stage.Over
                if (pair.wasTap(touches.time)) tapped(touches.time)
            }
            Stage.Three -> stage = Stage.Over
            Stage.None, Stage.Over -> Unit
        }
        if (last) stage = Stage.None
    }

    private fun tapped(time: Long) {
        lastPairTap = if (pairAgain) null else time
        if (pairAgain) hands.resetView() else pairTap(time)
    }

    private fun Touches.finger(id: Int) = fingers.firstOrNull { it.id == id }

    private fun Touches.middle() = fingers.map { it.x }.average().toFloat()
}

/** Every finger goes to the other device as it is. For devices with a touch screen. */
class RawReader(private val hands: Hands) : TouchReader {
    /** The fingers that are down over there, and where each was last. */
    private val sent = mutableMapOf<Int, Finger>()

    override val alarm: Long? = null
    override fun timeUp(now: Long) = Unit

    override fun touch(touches: Touches) {
        val changed = touches.fingers.firstOrNull { it.id == touches.changed }
        when (touches.phase) {
            TouchPhase.Down -> if (changed != null && hands.holds(changed.x, changed.y)) {
                send(changed, TouchPhase.Down)
            }
            TouchPhase.Move -> touches.fingers.forEach {
                val last = sent[it.id]
                if (last != null && (last.x != it.x || last.y != it.y)) send(it, TouchPhase.Move)
            }
            TouchPhase.Up -> if (changed != null && changed.id in sent) {
                send(changed, TouchPhase.Up)
                sent.remove(changed.id)
            }
            TouchPhase.Cancel -> stop()
        }
    }

    override fun stop() {
        sent.values.toList().forEach { send(it, TouchPhase.Cancel) }
        sent.clear()
    }

    private fun send(finger: Finger, phase: TouchPhase) {
        sent[finger.id] = finger
        hands.touch(finger.id, phase, finger.x, finger.y)
    }
}
