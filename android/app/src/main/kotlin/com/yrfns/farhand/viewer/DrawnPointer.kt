package com.yrfns.farhand.viewer

import com.yrfns.farhand.core.PointerLook

/**
 * What this phone knows of a PC's pointer that it draws itself. Both must agree on where it is,
 * so moves say a place and not a distance. Only while a program hides it, as games do, distances
 * go out again, because then the program counts those.
 */
class DrawnPointer {
    /** The pictures come without it. */
    var on = false
        private set
    var look = PointerLook.Arrow
        private set
    /** Nothing sent from here says where it is: not yet, or fingers are on a touch screen now. */
    private var unplaced = true
    private var drifted = false

    val shows get() = on && !unplaced && look != PointerLook.Hidden
    val needsPlaces get() = on && look != PointerLook.Hidden

    /** With each session, which starts with the pointer in its pictures. */
    fun start(on: Boolean) {
        this.on = on
        look = PointerLook.Arrow
        unplaced = true
        drifted = false
    }

    fun placed() {
        unplaced = false
        drifted = false
    }

    fun movedBy() {
        drifted = true
    }

    fun touched() {
        unplaced = true
    }

    /** Whether it shows again after moves that this phone couldn't follow, so it has to be placed. */
    fun looks(like: PointerLook): Boolean {
        look = like
        return drifted && needsPlaces
    }
}
