package com.yrfns.farhand.viewer

import com.yrfns.farhand.R
import com.yrfns.farhand.core.Platform
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.askYes

/** Turns the other device's own screen dark. It starts off with each session. */
class DarkSwitch(private val activity: FarhandActivity, private val link: ViewerLink, private val buttons: ViewerButtons) {
    /** Null for a device that hasn't said that it has a way. */
    private var on: Boolean? = null

    /** Whoever only looks can't have it: nobody there sees what is done meanwhile. */
    var allowed = false
        set(value) {
            field = value
            show()
        }

    fun newSession() {
        on = null
        show()
    }

    fun told(dark: Boolean) {
        val before = on
        on = dark
        show()
        if (before != null && before != dark) {
            activity.notice(activity.getString(if (dark) R.string.dark_now else R.string.dark_over))
        }
    }

    /** Lit again at once. Before it gets dark, what that means is said. */
    fun press(name: String, platform: Platform?) {
        if (on == true) return link.darkScreen(false)
        val title = activity.getString(R.string.dark_sure, name)
        val more = when (platform) {
            Platform.Windows -> R.string.dark_why_windows
            Platform.Android -> R.string.dark_why_phone
            Platform.Linux, null -> null
        }
        val why = listOfNotNull(R.string.dark_why, more)
        activity.askYes(title, why.joinToString("\n\n", transform = activity::getString), activity.getString(R.string.dark_do)) {
            link.darkScreen(true)
        }
    }

    private fun show() = buttons.dark(on.takeIf { allowed })
}
