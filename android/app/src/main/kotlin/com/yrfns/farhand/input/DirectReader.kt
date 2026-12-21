package com.yrfns.farhand.input

import com.yrfns.farhand.core.PointerButton
import kotlin.math.hypot

/** The finger is where the pointer is: tap to click, drag to drag, hold for the right button. */
class DirectReader(sizes: GestureSizes, hands: Hands) : PointerReader(sizes, hands, aimScroll = true) {
    private enum class One { Idle, Waiting, Moved, Dragging }

    private var one = One.Idle
    private var startX = 0f
    private var startY = 0f
    private var startTime = 0L
    private var tapX = 0f
    private var tapY = 0f
    private var tapTime: Long? = null

    override var alarm: Long? = null
        private set

    override fun oneDown(finger: Finger, time: Long) {
        if (!hands.holds(finger.x, finger.y)) return
        one = One.Waiting
        startX = finger.x
        startY = finger.y
        startTime = time
        alarm = time + sizes.longPress
    }

    override fun oneMove(finger: Finger, time: Long) {
        if (one == One.Waiting && hypot(finger.x - startX, finger.y - startY) >= sizes.slop) {
            one = One.Moved
            alarm = null
        }
        if (one == One.Moved && time - startTime >= sizes.settle) beginDrag()
        if (one == One.Dragging) hands.pointerTo(finger.x, finger.y)
    }

    override fun oneUp(finger: Finger, time: Long) {
        alarm = null
        if (one == One.Moved) beginDrag()
        when (one) {
            One.Waiting -> click(time)
            One.Dragging -> {
                hands.pointerTo(finger.x, finger.y)
                hands.button(PointerButton.Left, false)
            }
            One.Idle, One.Moved -> Unit
        }
        one = One.Idle
    }

    override fun oneYields(time: Long): Boolean {
        if (one == One.Dragging) return false
        alarm = null
        one = One.Idle
        return true
    }

    override fun oneCancel() {
        if (one == One.Dragging) hands.button(PointerButton.Left, false)
        alarm = null
        one = One.Idle
    }

    override fun timeUp(now: Long) {
        if (now < (alarm ?: return)) return
        alarm = null
        if (one != One.Waiting) return
        one = One.Idle
        hands.pointerTo(startX, startY)
        hands.button(PointerButton.Right, true)
        hands.button(PointerButton.Right, false)
        hands.feel()
    }

    override fun pairTap(time: Long) = Unit
    override fun pairTapWasHalf() = Unit

    private fun beginDrag() {
        one = One.Dragging
        tapTime = null
        hands.pointerTo(startX, startY)
        hands.button(PointerButton.Left, true)
    }

    /** PCs count a double click only when both are within a few pixels, which fingers aren't. */
    private fun click(time: Long) {
        val before = tapTime
        val again = before != null && startTime - before <= sizes.doubleTap &&
            hypot(startX - tapX, startY - tapY) <= sizes.sameSpot
        if (!again) {
            tapX = startX
            tapY = startY
        }
        tapTime = time
        hands.pointerTo(tapX, tapY)
        hands.button(PointerButton.Left, true)
        hands.button(PointerButton.Left, false)
    }
}
