package com.yrfns.farhand.host

import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase

/**
 * A mouse, for a phone that has fingers: the left button is a finger, the
 * right one a finger that stays long enough to open a menu. Places run from 0
 * to 1. [hand] is asked each time, because the way to touch can change.
 */
internal class MouseHand(
    private val hand: () -> Hand,
    /** The screen in pixels, for a pointer that moves by pixels. */
    private val screen: () -> Size,
    private val clock: () -> Long,
    /** Runs a job after so many milliseconds. */
    private val later: (Long, () -> Unit) -> Unit,
) {
    var x = 0.5f
        private set
    var y = 0.5f
        private set
    private var left = false
    private var right = false
    private var rightDownAt = 0L

    /** Goes up with each press, so that a late lift knows whose it was. */
    private var rightPress = 0

    fun moveTo(toX: Float, toY: Float) {
        x = toX.coerceIn(0f, 1f)
        y = toY.coerceIn(0f, 1f)
        if (left) hand().finger(LEFT, TouchPhase.Move, x, y)
        if (right) hand().finger(RIGHT, TouchPhase.Move, x, y)
        if (!left && !right) hand().hover(x, y)
    }

    fun moveBy(dx: Float, dy: Float) {
        val size = screen()
        moveTo(x + dx / size.width, y + dy / size.height)
    }

    fun button(button: PointerButton, down: Boolean) {
        when (button) {
            PointerButton.Left -> if (left != down) {
                left = down
                hand().finger(LEFT, if (down) TouchPhase.Down else TouchPhase.Up, x, y)
            }
            PointerButton.Right -> if (down) pressRight() else liftRight()
            PointerButton.Middle -> hand().middle(down, x, y)
            PointerButton.Back -> if (down) hand().system(SystemKey.Back)
            PointerButton.Forward -> hand().forward(down)
        }
    }

    fun wheel(dx: Float, dy: Float) = hand().wheel(x, y, dx, dy)

    /** The fingers are up again, whoever lifted them. */
    fun forget() {
        left = false
        right = false
        rightPress++
    }

    private fun pressRight() {
        if (right) return
        right = true
        rightPress++
        rightDownAt = clock()
        hand().finger(RIGHT, TouchPhase.Down, x, y)
    }

    private fun liftRight() {
        if (!right) return
        val press = rightPress
        val rest = rightDownAt + LONG_PRESS_MILLIS - clock()
        if (rest <= 0) return endRight(press)
        later(rest) { endRight(press) }
    }

    private fun endRight(press: Int) {
        if (!right || press != rightPress) return
        right = false
        hand().finger(RIGHT, TouchPhase.Up, x, y)
    }

    companion object {
        /** A viewer's own fingers are numbered from 0 to 255. */
        const val LEFT = 256
        const val RIGHT = 257
        const val WHEEL = 258

        /** Android's default is 400, and people can make it longer. */
        const val LONG_PRESS_MILLIS = 650L
    }
}

/**
 * A wheel, for a phone that can only be swiped. The finger goes down at the
 * pointer, follows the wheel, and rests before it lifts, so nothing is flung.
 * Everything here is in pixels.
 */
internal class WheelFinger(private val touch: (TouchPhase, Float, Float) -> Unit) {
    private var down = false
    private var x = 0f
    private var y = 0f

    /** The content is to move by [dx] and [dy], so the finger goes the other way. */
    fun turn(atX: Float, atY: Float, dx: Float, dy: Float, screen: Size, slop: Float) {
        val inX = Range(screen.width)
        val inY = Range(screen.height)
        if (down && (x - dx !in inX || y - dy !in inY)) stop()
        if (!down) {
            down = true
            x = inX.start(atX, dx + sign(dx) * slop)
            y = inY.start(atY, dy + sign(dy) * slop)
            touch(TouchPhase.Down, x, y)
            // Android ignores a finger's first few pixels.
            x -= sign(dx) * slop
            y -= sign(dy) * slop
        }
        x = inX.clamp(x - dx)
        y = inY.clamp(y - dy)
        touch(TouchPhase.Move, x, y)
    }

    fun stop() {
        if (down) touch(TouchPhase.Up, x, y)
        down = false
    }

    private fun sign(value: Float): Float = if (value > 0) 1f else if (value < 0) -1f else 0f

    /** Away from the edges, where a swipe means Back or Home. */
    private class Range(size: Int) {
        private val low = size * 0.08f
        private val high = size * 0.92f

        operator fun contains(value: Float) = value in low..high
        fun clamp(value: Float) = value.coerceIn(low, high)

        /** As near to the pointer as leaves room for the first turn. */
        fun start(at: Float, move: Float) = clamp(clamp(clamp(at) - move) + move)
    }
}
