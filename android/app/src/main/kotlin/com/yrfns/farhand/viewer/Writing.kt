package com.yrfns.farhand.viewer

import android.view.View
import android.view.Window
import android.view.WindowInsets
import android.view.inputmethod.InputMethodManager

/**
 * Which of the two is up: the phone's keyboard, and the row of keys above it. The row also comes
 * alone, for Home or a volume key without half of the picture being covered.
 */
class Writing(
    private val window: Window,
    private val keyboard: KeyboardInput,
    private val row: KeyRow,
    /** What the row covers of the picture has changed. */
    private val covers: () -> Unit,
) {
    /** The keyboard takes a moment to come up. Only after that its absence means that it left. */
    private var seen = false
    /** The row was asked for by itself, so it stays when the keyboard goes. */
    private var rowAlone = false

    fun keyboard() = if (keyboard.writing) stop() else start()

    /** The row without the keyboard, or neither. */
    fun keys() {
        rowAlone = keyboard.writing || row.visibility != View.VISIBLE
        if (keyboard.writing) stop() else show(rowAlone)
    }

    /** How high the phone's keyboard is now. */
    fun height(ime: Int) {
        if (ime > 0 && keyboard.writing) seen = true
        if (ime == 0 && seen) stop() else row.requestLayout()
    }

    private fun start() {
        keyboard.writing = true
        seen = false
        show(true)
        keyboard.requestFocus()
        val manager = keyboard.context.getSystemService(InputMethodManager::class.java)
        manager.restartInput(keyboard)
        // A moment later, once Android sees that this view takes text now.
        keyboard.post { manager.showSoftInput(keyboard, 0) }
    }

    private fun stop() {
        keyboard.startOver()
        keyboard.writing = false
        seen = false
        window.insetsController?.hide(WindowInsets.Type.ime())
        show(rowAlone)
    }

    private fun show(show: Boolean) {
        row.visibility = if (show) View.VISIBLE else View.GONE
        covers()
    }
}
