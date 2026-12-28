package com.yrfns.farhand.viewer

import android.view.View
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Rights
import com.yrfns.farhand.input.TouchMode

/** The toolbar's buttons. Those that the other device doesn't allow aren't there. */
class ViewerButtons(toolbar: Toolbar, private val actions: Actions) {
    interface Actions {
        fun mode()
        fun keyboard()
        fun keys()
        fun screens()
        fun quality()
        fun sound()
        fun clipboard()
        fun files()
        fun getFiles()
        fun dark()
        fun power()
        fun stats()
        fun disconnect()
    }

    private val mode = toolbar.add(R.drawable.ic_mouse, R.string.mode, actions::mode)
    private val keyboard = toolbar.add(R.drawable.ic_keyboard, R.string.keyboard, actions::keyboard)
    private val keys = toolbar.add(R.drawable.ic_keys, R.string.keys, actions::keys)
    private val screens = toolbar.add(R.drawable.ic_screens, R.string.screens, actions::screens)
    private val sound = toolbar.add(R.drawable.ic_sound, R.string.sound, actions::sound)
    private val clipboard = toolbar.add(R.drawable.ic_clipboard, R.string.send_clipboard, actions::clipboard)
    private val files = toolbar.add(R.drawable.ic_send_file, R.string.send_files, actions::files)

    private val getFiles = toolbar.add(R.drawable.ic_get_file, R.string.get_files, actions::getFiles)

    init {
        toolbar.add(R.drawable.ic_quality, R.string.quality, actions::quality)
        toolbar.add(R.drawable.ic_stats, R.string.stats, actions::stats)
    }

    private val dark = toolbar.add(R.drawable.ic_dark, R.string.dark_screen, actions::dark)
    private val power = toolbar.add(R.drawable.ic_power, R.string.power, actions::power)

    init {
        toolbar.add(R.drawable.ic_close, R.string.disconnect, actions::disconnect)
        screens(false)
        dark(null)
    }

    /** Only a PC can be put to sleep or started again from here. */
    fun rights(rights: Rights, isPc: Boolean) {
        mode.view.show(rights.control)
        keyboard.view.show(rights.control)
        keys.view.show(rights.control)
        clipboard.view.show(rights.clipboard)
        files.view.show(rights.files)
        getFiles.view.show(rights.view && rights.control)
        power.view.show(rights.control && isPc)
    }

    fun screens(show: Boolean) = screens.view.show(show)

    fun mode(name: String) {
        mode.name.text = name
        mode.view.stateDescription = name
    }

    fun sound(on: Boolean) {
        sound.icon.setImageResource(if (on) R.drawable.ic_sound else R.drawable.ic_sound_off)
        sound.view.stateDescription = sound.view.context.getString(if (on) R.string.on else R.string.off)
    }

    /** Null for a device that has no way to it, or doesn't let this phone control it. */
    fun dark(on: Boolean?) {
        dark.view.show(on != null)
        val context = dark.view.context
        dark.name.text = context.getString(if (on == true) R.string.dark_is_on else R.string.dark_screen)
        dark.view.stateDescription = context.getString(if (on == true) R.string.on else R.string.off)
    }

    private fun View.show(show: Boolean) {
        visibility = if (show) View.VISIBLE else View.GONE
    }
}

/** The three ways that fingers work. */
fun modeName(mode: TouchMode) = when (mode) {
    TouchMode.Direct -> R.string.mode_direct
    TouchMode.Trackpad -> R.string.mode_trackpad
    TouchMode.Touch -> R.string.mode_touch
}

fun modeHelp(mode: TouchMode) = when (mode) {
    TouchMode.Direct -> R.string.mode_direct_help
    TouchMode.Trackpad -> R.string.mode_trackpad_help
    TouchMode.Touch -> R.string.mode_touch_help
}
