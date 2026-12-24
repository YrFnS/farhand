package com.yrfns.farhand.settings

import android.content.Context
import com.yrfns.farhand.input.TouchMode
import com.yrfns.farhand.viewer.TextSize

/** What the core doesn't need to know. The core keeps its own settings in its own folder. */
class AppPrefs(context: Context) {
    private val file = context.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val watchers = mutableListOf<() -> Unit>()

    /** Reachable while no screen of the app shows. Off until the owner wants it. */
    var reachable: Boolean
        get() = file.getBoolean("reachable", false)
        set(value) = put { putBoolean("reachable", value) }

    var lockOpening: Boolean
        get() = file.getBoolean("lock_opening", true)
        set(value) = put { putBoolean("lock_opening", value) }

    var lockConnecting: Boolean
        get() = file.getBoolean("lock_connecting", true)
        set(value) = put { putBoolean("lock_connecting", value) }

    /** How long the app may be away before it asks again. */
    var lockAfterSeconds: Int
        get() = file.getInt("lock_after", 60)
        set(value) = put { putInt("lock_after", value) }

    /** What a finger does on a PC's picture. Android devices always start with plain touch. */
    var touchMode: TouchMode
        get() = TouchMode.entries.firstOrNull { it.name == file.getString("touch_mode", null) } ?: TouchMode.Direct
        set(value) = put { putString("touch_mode", value.name) }

    var pointerSpeedPercent: Int
        get() = file.getInt("pointer_speed", 100)
        set(value) = put { putInt("pointer_speed", value) }

    var reverseScroll: Boolean
        get() = file.getBoolean("reverse_scroll", false)
        set(value) = put { putBoolean("reverse_scroll", value) }

    /** This phone draws the pointer over a PC's picture. */
    var drawPointer: Boolean
        get() = file.getBoolean("draw_pointer", true)
        set(value) = put { putBoolean("draw_pointer", value) }

    var showStats: Boolean
        get() = file.getBoolean("stats", false)
        set(value) = put { putBoolean("stats", value) }

    /** Ask for a picture no larger than this phone shows, which is quicker. */
    var fitToPhone: Boolean
        get() = file.getBoolean("fit", true)
        set(value) = put { putBoolean("fit", value) }

    /** Ask a PC for a screen in this phone's shape. Off until the owner wants it, as it moves all windows. */
    var ownScreen: Boolean
        get() = file.getBoolean("own_screen", false)
        set(value) = put { putBoolean("own_screen", value) }

    var ownScreenText: TextSize
        get() = TextSize.entries.firstOrNull { it.name == file.getString("own_screen_text", null) } ?: TextSize.Medium
        set(value) = put { putString("own_screen_text", value.name) }

    var sound: Boolean
        get() = file.getBoolean("sound", true)
        set(value) = put { putBoolean("sound", value) }

    /** Received files whose move to Downloads has begun, in case the app is stopped halfway. */
    var unmoved: Set<String>
        get() = file.getStringSet("unmoved", null)?.toSet().orEmpty()
        set(value) = put { putStringSet("unmoved", value) }

    fun watch(changed: () -> Unit) {
        watchers += changed
    }

    private fun put(change: android.content.SharedPreferences.Editor.() -> Unit) {
        file.edit().apply(change).apply()
        watchers.forEach { it() }
    }
}
