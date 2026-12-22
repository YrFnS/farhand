package com.yrfns.farhand.input

import com.yrfns.farhand.core.PointerButton
import kotlin.math.hypot

/**
 * The glass is a trackpad. The left button goes down with a tap at once and comes up a moment
 * later, so that a finger that lands again in between drags.
 */
class TrackpadReader(sizes: GestureSizes, hands: Hands) : PointerReader(sizes, hands, aimScroll = false) {
    private var down = false
    private var moved = false
    private var held = false
    private var startTime = 0L
    private var startX = 0f
    private var startY = 0f
    private var lastX = 0f
    private var lastY = 0f
    private var lastTime = 0L
    private var releaseAt: Long? = null
    private var rightAt: Long? = null

    override val alarm: Long? get() = listOfNotNull(releaseAt, rightAt).minOrNull()

    override fun oneDown(finger: Finger, time: Long) {
        // With the release still due, the button is down and this finger takes it over.
        releaseAt = null
        down = true
        moved = false
        startTime = time
        startX = finger.x
        startY = finger.y
    }

    override fun oneMove(finger: Finger, time: Long) {
        if (!down) return
        if (!moved) {
            if (hypot(finger.x - startX, finger.y - startY) < sizes.slop) return
            moved = true
        } else {
            val dx = finger.x - lastX
            val dy = finger.y - lastY
            val dp = hypot(dx, dy) / sizes.density
            val gain = pointerGain(dp / (time - lastTime).coerceIn(1, 100)) * sizes.pointerSpeed
            if (dx != 0f || dy != 0f) hands.pointerBy(dx * gain, dy * gain)
        }
        lastX = finger.x
        lastY = finger.y
        lastTime = time
    }

    override fun oneUp(finger: Finger, time: Long) {
        down = false
        val tap = !moved && time - startTime <= sizes.tap
        if (held) left(false)
        if (tap) {
            left(true)
            releaseAt = time + sizes.tapDrag
        }
    }

    override fun oneYields(time: Long): Boolean {
        if (held && moved) return false
        oneCancel()
        return true
    }

    override fun oneCancel() {
        down = false
        releaseAt = null
        if (held) left(false)
    }

    override fun stop() {
        super.stop()
        rightAt = null
    }

    override fun timeUp(now: Long) {
        if (releaseAt?.let { now >= it } == true) {
            releaseAt = null
            left(false)
        }
        if (rightAt?.let { now >= it } == true) {
            rightAt = null
            rightClick()
        }
    }

    /** Only a zoomed view has a double tap to wait for. */
    override fun pairTap(time: Long) {
        if (hands.zoomed) rightAt = time + sizes.doubleTap else rightClick()
    }

    override fun pairTapWasHalf() {
        rightAt = null
    }

    private fun rightClick() {
        hands.button(PointerButton.Right, true)
        hands.button(PointerButton.Right, false)
    }

    private fun left(down: Boolean) {
        held = down
        hands.button(PointerButton.Left, down)
    }
}

/** Slow fingers aim, fast ones cross the screen. `speed` is in dp a millisecond. */
fun pointerGain(speed: Float): Float = (0.8f + 1.4f * speed).coerceIn(0.8f, 3.6f)
