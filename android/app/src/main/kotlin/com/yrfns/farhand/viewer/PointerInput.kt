package com.yrfns.farhand.viewer

import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.input.DirectReader
import com.yrfns.farhand.input.Finger
import com.yrfns.farhand.input.GestureSizes
import com.yrfns.farhand.input.Hands
import com.yrfns.farhand.input.RawReader
import com.yrfns.farhand.input.TouchMode
import com.yrfns.farhand.input.TouchReader
import com.yrfns.farhand.input.Touches
import com.yrfns.farhand.input.TrackpadReader

/**
 * Sorts Android's events by what made them. Fingers go to the reader of the chosen mode. A real
 * mouse and a stylus are already what the other device wants, in every mode.
 */
class PointerInput(
    private val view: View,
    private val sizes: GestureSizes,
    private val hands: Hands,
    /** A mouse was seen in trackpad mode, where it should have the phone's own pointer's place. */
    private val capture: () -> Unit,
) {
    private var reader: TouchReader = DirectReader(sizes, hands)
    private val alarm = Runnable { ring() }
    private var mouseButtons = 0
    private var penButton: PointerButton? = null

    /** When the back button of a mouse last changed. Android makes a Back of its own from it. */
    var mouseBackAt = 0L
        private set

    var mode = TouchMode.Direct
        set(value) {
            if (field == value) return
            field = value
            stop()
            reader = when (value) {
                TouchMode.Direct -> DirectReader(sizes, hands)
                TouchMode.Trackpad -> TrackpadReader(sizes, hands)
                TouchMode.Touch -> RawReader(hands)
            }
        }

    /** Lets go of whatever is held. */
    fun stop() {
        view.removeCallbacks(alarm)
        reader.stop()
        mouse(0)
        pen(null)
    }

    fun touch(event: MotionEvent): Boolean {
        when (event.getToolType(0)) {
            MotionEvent.TOOL_TYPE_MOUSE -> mouse(event)
            MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER ->
                if (mode == TouchMode.Touch) fingers(event) else pen(event)
            else -> fingers(event)
        }
        return true
    }

    /** What moves without touching: hovering, wheels and the extra buttons of a mouse. */
    fun generic(event: MotionEvent): Boolean {
        if (!event.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return false
        when (event.getToolType(0)) {
            MotionEvent.TOOL_TYPE_MOUSE -> mouse(event)
            MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> if (mode != TouchMode.Touch) pen(event)
            else -> return false
        }
        return true
    }

    /** A mouse whose own pointer Android hid, so that it moves without end. */
    fun captured(event: MotionEvent): Boolean {
        if (!event.isFromSource(InputDevice.SOURCE_MOUSE_RELATIVE)) return false
        var dx = event.x
        var dy = event.y
        for (i in 0 until event.historySize) {
            dx += event.getHistoricalX(i)
            dy += event.getHistoricalY(i)
        }
        val moved = event.actionMasked == MotionEvent.ACTION_MOVE
        if (moved && (dx != 0f || dy != 0f)) hands.pointerBy(dx * sizes.pointerSpeed, dy * sizes.pointerSpeed)
        if (event.actionMasked == MotionEvent.ACTION_SCROLL) wheel(event)
        mouse(event.buttonState)
        return true
    }

    private fun mouse(event: MotionEvent) {
        if (mode == TouchMode.Trackpad) capture()
        when (event.actionMasked) {
            MotionEvent.ACTION_SCROLL -> {
                hands.pointerTo(event.x, event.y)
                wheel(event)
            }
            MotionEvent.ACTION_HOVER_EXIT -> Unit
            else -> hands.pointerTo(event.x, event.y)
        }
        mouse(event.buttonState)
    }

    /** Android counts a wheel upwards, farhand downwards. */
    private fun wheel(event: MotionEvent) = hands.scroll(
        event.getAxisValue(MotionEvent.AXIS_HSCROLL),
        -event.getAxisValue(MotionEvent.AXIS_VSCROLL),
    )

    private fun mouse(buttons: Int) {
        val changed = buttons xor mouseButtons
        mouseButtons = buttons
        if (changed and MotionEvent.BUTTON_BACK != 0) mouseBackAt = android.os.SystemClock.uptimeMillis()
        for ((bit, button) in BUTTONS) if (changed and bit != 0) hands.button(button, buttons and bit != 0)
    }

    /** The tip is the left button, the tip with the pen's own button pressed the right one. */
    private fun pen(event: MotionEvent) {
        if (event.actionMasked != MotionEvent.ACTION_HOVER_EXIT) hands.pointerTo(event.x, event.y)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val right = event.buttonState and MotionEvent.BUTTON_STYLUS_PRIMARY != 0
                pen(if (right) PointerButton.Right else PointerButton.Left)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> pen(null)
        }
    }

    private fun pen(button: PointerButton?) {
        penButton?.let { hands.button(it, false) }
        penButton = button
        button?.let { hands.button(it, true) }
    }

    private fun fingers(event: MotionEvent) {
        val phase = when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> TouchPhase.Down
            MotionEvent.ACTION_MOVE -> TouchPhase.Move
            // Android took a palm for a finger and now takes it back.
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP ->
                if (event.flags and MotionEvent.FLAG_CANCELED != 0) TouchPhase.Cancel else TouchPhase.Up
            MotionEvent.ACTION_CANCEL -> TouchPhase.Cancel
            else -> return
        }
        val fingers = List(event.pointerCount) { Finger(event.getPointerId(it), event.getX(it), event.getY(it)) }
        reader.touch(Touches(phase, event.eventTime, event.getPointerId(event.actionIndex), fingers))
        setAlarm()
    }

    private fun ring() {
        reader.timeUp(android.os.SystemClock.uptimeMillis())
        setAlarm()
    }

    private fun setAlarm() {
        view.removeCallbacks(alarm)
        val at = reader.alarm ?: return
        view.postDelayed(alarm, (at - android.os.SystemClock.uptimeMillis()).coerceAtLeast(0))
    }

    private companion object {
        val BUTTONS = listOf(
            MotionEvent.BUTTON_PRIMARY to PointerButton.Left,
            MotionEvent.BUTTON_SECONDARY to PointerButton.Right,
            MotionEvent.BUTTON_TERTIARY to PointerButton.Middle,
            MotionEvent.BUTTON_BACK to PointerButton.Back,
            MotionEvent.BUTTON_FORWARD to PointerButton.Forward,
        )
    }
}
