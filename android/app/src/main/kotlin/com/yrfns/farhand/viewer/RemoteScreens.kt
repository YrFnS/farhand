package com.yrfns.farhand.viewer

import com.yrfns.farhand.R
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.settings.AppPrefs
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.choose

/** The other device's screens, and this phone's own among them. `look` shows one of them. */
class RemoteScreens(
    private val activity: FarhandActivity, link: ViewerLink, private val prefs: AppPrefs, private val look: (Screen) -> Unit,
) {
    val own = OwnScreen(activity.resources.displayMetrics.density, link::ownScreen).apply {
        text = prefs.ownScreenText
        turn(prefs.ownScreen)
    }
    var all: List<Screen> = emptyList()

    /** There is something to choose. */
    val several get() = all.size > 1 || own.available

    /** The picture's room on this phone, which is the shape to ask for. */
    fun follow(stage: Stage) {
        // While the phone turns, it has other sizes for a moment.
        val measure = Runnable { own.room(stage.width, stage.height) }
        stage.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            stage.removeCallbacks(measure)
            stage.postDelayed(measure, SETTLE_MILLIS)
        }
    }

    /** Shows this phone's own as soon as it is there. */
    fun own(id: Int?, shown: Screen?) {
        own.told(id)
        if (id != shown?.id) all.firstOrNull { it.id == id }?.let(look)
    }

    /** The one `step` further on, or null where there is no other with anything on it. */
    fun beside(shown: Screen?, step: Int): Screen? {
        if (all.size < 2 || own.id != null) return null
        return all[(all.indexOfFirst { it.id == shown?.id } + step).mod(all.size)]
    }

    fun choose(shown: Screen?, say: (String) -> Unit) {
        val real = all.filter { it.id != own.id }
        val rows = real.map { it.id to activity.getString(R.string.screen_name, it.name, it.width, it.height) } +
            listOfNotNull((OWN to activity.getString(R.string.own_screen)).takeIf { own.available })
        activity.choose(activity.getString(R.string.screens), rows, if (own.id != null) OWN else shown?.id) { row ->
            // All windows are on one or the other, so this phone looks at one of them.
            prefs.ownScreen = row == OWN
            own.turn(row == OWN)
            if (row == OWN) say(activity.getString(R.string.own_screen_help)) else look(real.first { it.id == row })
        }
    }

    private companion object {
        const val OWN = Int.MIN_VALUE
        const val SETTLE_MILLIS = 300L
    }
}
