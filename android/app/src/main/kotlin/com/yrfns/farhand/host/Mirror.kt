package com.yrfns.farhand.host

import android.view.Surface

/** One way to get this phone's screen: Android's screen sharing, or the helper. */
internal interface Mirror : AutoCloseable {
    /** The screen as it is now. Asked for often, to notice a turned or unfolded phone. */
    fun geometry(): Geometry

    /** Sends the screen to [surface] from now on, scaled to [size], and no longer to the one before. */
    fun show(surface: Surface, size: Size, dpi: Int)

    /** Throws when the sharing has ended by itself. */
    fun check()
}
