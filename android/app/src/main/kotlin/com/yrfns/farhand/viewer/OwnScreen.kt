package com.yrfns.farhand.viewer

import com.yrfns.farhand.core.ScreenShape
import kotlin.math.roundToInt

/** How large text is on a screen of this phone's own, in percent of this phone's own text. */
enum class TextSize(val percent: Int) { Small(50), Medium(67), Large(85) }

/**
 * The screen in this phone's shape that a PC with Hyprland can add for it. All windows go there and
 * back again when it ends. `ask` tells the other device what is wanted, once for each change.
 */
class OwnScreen(private val density: Float, private val ask: (ScreenShape?) -> Unit) {
    private var possible = false
    private var asked: ScreenShape? = null
    private var width = 0
    private var height = 0

    /** Its number among the other device's screens, while it is there. */
    var id: Int? = null
        private set

    /** The owner wants one wherever there can be one. */
    var wanted = false
        private set

    /** Such a screen moves every window over there, so whoever only looks can't have one. */
    var allowed = false
        set(value) = change { field = value }
    var text = TextSize.Medium
        set(value) = change { field = value }
    var fps = 60
        set(value) = change { field = value }

    val available get() = possible && allowed

    /** The room for the picture on this phone, which turning it changes. */
    fun room(width: Int, height: Int) = change {
        this.width = width
        this.height = height
    }

    fun turn(on: Boolean) = change {
        wanted = on
        // One that failed before is tried again.
        if (id == null) asked = null
    }

    fun newSession() {
        possible = false
        id = null
        asked = null
    }

    fun told(screen: Int?) {
        id = screen
        if (!possible) change { possible = true }
    }

    private inline fun change(change: () -> Unit) {
        change()
        val shape = ScreenShape(width, height, (density * text.percent).roundToInt(), fps)
            .takeIf { wanted && available && width > 0 && height > 0 }
        if (shape == asked) return
        asked = shape
        ask(shape)
    }
}
