package com.yrfns.farhand.host

import com.yrfns.farhand.core.TouchPhase
import kotlin.math.roundToInt

/**
 * Turns live fingers into the short strokes that accessibility gestures are
 * made of. Android takes one gesture at a time, and to keep a finger down its
 * next stroke must start exactly where the last one ended, with every finger
 * that is down taking part. [step] gives the next gesture; it is asked for
 * again when Android says the last one has ended.
 */
internal class GestureChain {
    /**
     * One finger's part in a gesture. `finger` stays the same for as long as
     * it is down and is never used again. Places are pixels.
     */
    data class Stroke(
        val finger: Long,
        val fromX: Float,
        val fromY: Float,
        val toX: Float,
        val toY: Float,
        /** It was down already. */
        val continues: Boolean,
        /** It stays down afterwards. */
        val more: Boolean,
    )

    private class Finger(val key: Long, val id: Int, val turn: Long, var x: Float, var y: Float) {
        var toX = x
        var toY = y
        var started = false
        var lifted = false
    }

    private val fingers = ArrayList<Finger>()
    private var keys = 0L
    private var turn = 0L

    fun touch(id: Int, phase: TouchPhase, atX: Float, atY: Float) {
        val x = exact(atX)
        val y = exact(atY)
        val finger = fingers.lastOrNull { it.id == id && !it.lifted }
        when (phase) {
            TouchPhase.Down -> {
                finger?.lifted = true
                down(id, x, y)
            }
            TouchPhase.Move -> finger?.let { it.toX = x; it.toY = y }
            // A gesture can't be taken back, only ended where it is.
            TouchPhase.Up, TouchPhase.Cancel -> finger?.lifted = true
        }
    }

    private fun down(id: Int, x: Float, y: Float) {
        if (fingers.count { !it.lifted } >= MOST_FINGERS || fingers.size >= MOST_WAITING) return
        // A tap that follows a tap must not become a tap with two fingers.
        if (fingers.all { it.lifted }) turn++
        fingers.add(Finger(keys++, id, turn, x, y))
    }

    /** The next gesture, or nothing when no finger did anything new. */
    fun step(): List<Stroke> {
        val first = fingers.firstOrNull()?.turn ?: return emptyList()
        val ids = HashSet<Int>()
        // The same finger twice in one turn: the second time waits for the first.
        val able = fingers.filter { it.turn == first && ids.add(it.id) }
        // Those that are down must take part. The others wait until there is room.
        val room = MOST_FINGERS - able.count { it.started }
        val now = able.filter { it.started } + able.filter { !it.started }.take(room)
        if (now.none { !it.started || it.lifted || it.toX != it.x || it.toY != it.y }) return emptyList()
        val strokes = now.map {
            Stroke(it.key, it.x, it.y, it.toX, it.toY, continues = it.started, more = !it.lifted)
        }
        for (finger in now) {
            finger.x = finger.toX
            finger.y = finger.toY
            finger.started = true
        }
        fingers.removeAll(now.filter { it.lifted }.toSet())
        return strokes
    }

    /**
     * Android measures where a stroke ends as `from + (to - from)` and wants the next to begin
     * at that very number. Eighths of a pixel come out of that unrounded, any other fraction may
     * not, and then the finger would be lifted in the middle of a drag.
     */
    private fun exact(place: Float): Float = (place * 8).roundToInt() / 8f

    fun liftAll() = fingers.forEach { it.lifted = true }

    /** Android ended the gesture itself, as it does when a real finger touches the screen. */
    fun lost() = fingers.clear()

    private companion object {
        /** As many as hands have. */
        const val MOST_FINGERS = 10

        /** Taps that Android hasn't taken yet. Later ones are dropped. */
        const val MOST_WAITING = 40
    }
}
