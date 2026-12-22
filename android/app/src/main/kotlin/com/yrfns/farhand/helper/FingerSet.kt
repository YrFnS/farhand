package com.yrfns.farhand.helper

import android.view.MotionEvent
import com.yrfns.farhand.core.TouchPhase

/**
 * The fingers that are down, in the form Android wants them: each event names
 * every finger, and says which one of them it is about.
 */
internal class FingerSet {
    /** `pointer` is Android's number for a finger, from 0 up. Places are pixels. */
    data class Finger(val id: Int, val pointer: Int, val x: Float, val y: Float)

    /** What to send. `action` is a MotionEvent's, with the finger's index in it. */
    data class Event(val action: Int, val fingers: List<Finger>, val firstDown: Boolean)

    private val fingers = ArrayList<Finger>()

    /** Null when there is nothing to say, as for a finger that never went down. */
    fun touch(id: Int, phase: TouchPhase, x: Float, y: Float): Event? {
        val index = fingers.indexOfFirst { it.id == id }
        return when (phase) {
            TouchPhase.Down -> when {
                index >= 0 -> move(index, x, y)
                fingers.size >= MOST_FINGERS -> null
                else -> down(id, x, y)
            }
            TouchPhase.Move -> if (index >= 0) move(index, x, y) else null
            TouchPhase.Up -> if (index >= 0) up(index, x, y) else null
            // Android can only cancel all fingers at once.
            TouchPhase.Cancel -> if (index >= 0) cancel() else null
        }
    }

    fun cancel(): Event? {
        if (fingers.isEmpty()) return null
        val last = fingers.toList()
        fingers.clear()
        return Event(MotionEvent.ACTION_CANCEL, last, false)
    }

    private fun down(id: Int, x: Float, y: Float): Event {
        val pointer = (0 until MOST_FINGERS).first { free -> fingers.none { it.pointer == free } }
        fingers.add(Finger(id, pointer, x, y))
        val index = fingers.size - 1
        val action = if (index == 0) MotionEvent.ACTION_DOWN else withIndex(MotionEvent.ACTION_POINTER_DOWN, index)
        return Event(action, fingers.toList(), index == 0)
    }

    private fun move(index: Int, x: Float, y: Float): Event {
        fingers[index] = fingers[index].copy(x = x, y = y)
        return Event(MotionEvent.ACTION_MOVE, fingers.toList(), false)
    }

    private fun up(index: Int, x: Float, y: Float): Event {
        fingers[index] = fingers[index].copy(x = x, y = y)
        val all = fingers.toList()
        fingers.removeAt(index)
        val action = if (all.size == 1) MotionEvent.ACTION_UP else withIndex(MotionEvent.ACTION_POINTER_UP, index)
        return Event(action, all, false)
    }

    private fun withIndex(action: Int, index: Int) =
        action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)

    companion object {
        const val MOST_FINGERS = 10
    }
}
