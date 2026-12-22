package com.yrfns.farhand.host

import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase

/**
 * One way to touch this phone from a program: accessibility gestures, or the
 * helper. Places run from 0 to 1. Any call may throw a BackendException.
 */
internal interface Hand : AutoCloseable {
    fun finger(id: Int, phase: TouchPhase, x: Float, y: Float)

    /** A mouse over the screen with no button held. */
    fun hover(x: Float, y: Float)
    fun middle(down: Boolean, x: Float, y: Float)
    fun forward(down: Boolean)

    /** In notches. Positive is right and down. */
    fun wheel(x: Float, y: Float, dx: Float, dy: Float)
    fun key(usage: Int, down: Boolean)
    fun text(text: String)
    fun system(key: SystemKey)
    fun release()
}
