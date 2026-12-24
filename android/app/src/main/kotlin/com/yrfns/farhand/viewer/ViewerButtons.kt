package com.yrfns.farhand.viewer

import android.view.View
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Rights
import com.yrfns.farhand.input.TouchMode
import com.yrfns.farhand.node.NodeHolder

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

    init {
        toolbar.add(R.drawable.ic_quality, R.string.quality, actions::quality)
        toolbar.add(R.drawable.ic_stats, R.string.stats, actions::stats)
        toolbar.add(R.drawable.ic_close, R.string.disconnect, actions::disconnect)
        screens(false)
    }

    fun rights(rights: Rights) {
        mode.view.show(rights.control)
        keyboard.view.show(rights.control)
        keys.view.show(rights.control)
        clipboard.view.show(rights.clipboard)
        files.view.show(rights.files)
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

    private fun View.show(show: Boolean) {
        visibility = if (show) View.VISIBLE else View.GONE
    }
}

/**
 * Why nothing of the clipboard would be sent, or null. The core hands nothing on without a session,
 * or where this phone doesn't share, and says nothing of it.
 */
fun clipboardRefused(holder: NodeHolder, link: ViewerLink, device: String): Int? = when {
    link.state != ViewerLink.State.Live -> R.string.clipboard_not_connected
    holder.ask { it.settings }?.syncClipboard != true -> R.string.clipboard_off
    holder.device(device)?.rights?.clipboard != true -> R.string.clipboard_not_allowed
    else -> null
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
