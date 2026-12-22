package com.yrfns.farhand.host

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.InputMethod
import android.os.Bundle
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import android.view.inputmethod.EditorInfo
import com.yrfns.farhand.core.BackendException

/** Typing through an accessibility service, into whatever field has the cursor. */
internal class Typist {
    private val keys = Keys()

    fun key(service: AccessibilityService, usage: Int, down: Boolean) {
        val stroke = keys.press(usage, down, SystemClock.uptimeMillis()) ?: return
        val editor = editor(service)
        when {
            stroke.keyCode == KeyEvent.KEYCODE_ESCAPE -> navigate(service, stroke)
            editor == null -> navigate(service, stroke)
            isSubmit(service, stroke) -> if (stroke.down) submit(service, editor)
            else -> editor.sendKeyEvent(event(stroke))
        }
    }

    /** Lets go of the held keys. */
    fun release(service: AccessibilityService) {
        val editor = editor(service)
        keys.releaseAll().forEach { editor?.sendKeyEvent(event(it)) }
    }

    fun text(service: AccessibilityService, text: String) {
        if (!commit(text)) setText(service, text)
    }

    /** Types into the field that has the cursor. False when there is none that takes a keyboard. */
    fun commit(text: String): Boolean {
        val editor = TouchService.running?.let(::editor) ?: return false
        editor.commitText(text, 1, null)
        return true
    }

    private fun editor(service: AccessibilityService): InputMethod.AccessibilityInputConnection? =
        service.inputMethod?.takeIf { it.currentInputStarted }?.currentInputConnection

    private fun event(stroke: KeyStroke) = KeyEvent(
        stroke.downAt,
        SystemClock.uptimeMillis(),
        if (stroke.down) KeyEvent.ACTION_DOWN else KeyEvent.ACTION_UP,
        stroke.keyCode,
        stroke.repeat,
        stroke.meta,
        KeyCharacterMap.VIRTUAL_KEYBOARD,
        0,
        KeyEvent.FLAG_SOFT_KEYBOARD or KeyEvent.FLAG_KEEP_TOUCH_MODE,
        InputDevice.SOURCE_KEYBOARD,
    )

    /** Enter in a field with a button of its own, such as Search or Send. */
    private fun isSubmit(service: AccessibilityService, stroke: KeyStroke): Boolean {
        if (stroke.keyCode != KeyEvent.KEYCODE_ENTER && stroke.keyCode != KeyEvent.KEYCODE_NUMPAD_ENTER) return false
        if (!KeyEvent.metaStateHasNoModifiers(stroke.meta)) return false
        val options = service.inputMethod?.currentInputEditorInfo?.imeOptions ?: return false
        val action = options and EditorInfo.IME_MASK_ACTION
        return options and EditorInfo.IME_FLAG_NO_ENTER_ACTION == 0 &&
            action != EditorInfo.IME_ACTION_UNSPECIFIED && action != EditorInfo.IME_ACTION_NONE
    }

    private fun submit(service: AccessibilityService, editor: InputMethod.AccessibilityInputConnection) {
        val options = service.inputMethod?.currentInputEditorInfo?.imeOptions ?: return
        editor.performEditorAction(options and EditorInfo.IME_MASK_ACTION)
    }

    /** With no field to type in, keys can still move the focus as a remote control's do. */
    private fun navigate(service: AccessibilityService, stroke: KeyStroke) {
        if (!stroke.down) return
        val action = when (stroke.keyCode) {
            KeyEvent.KEYCODE_ESCAPE -> AccessibilityService.GLOBAL_ACTION_BACK
            KeyEvent.KEYCODE_DPAD_UP -> AccessibilityService.GLOBAL_ACTION_DPAD_UP
            KeyEvent.KEYCODE_DPAD_DOWN -> AccessibilityService.GLOBAL_ACTION_DPAD_DOWN
            KeyEvent.KEYCODE_DPAD_LEFT -> AccessibilityService.GLOBAL_ACTION_DPAD_LEFT
            KeyEvent.KEYCODE_DPAD_RIGHT -> AccessibilityService.GLOBAL_ACTION_DPAD_RIGHT
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> AccessibilityService.GLOBAL_ACTION_DPAD_CENTER
            KeyEvent.KEYCODE_SYSRQ -> AccessibilityService.GLOBAL_ACTION_TAKE_SCREENSHOT
            else -> return
        }
        service.performGlobalAction(action)
    }

    /** For a field that takes no keyboard: puts the whole text in, with ours at the cursor. */
    private fun setText(service: AccessibilityService, text: String) {
        service.clearCache()
        val field = service.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)?.takeIf { it.isEditable }
            ?: throw failed("Tap a text field on the phone first, then type.")
        val old = if (field.isShowingHintText) "" else field.text?.toString().orEmpty()
        // A password reads as dots, and they would replace what is there.
        if (field.isPassword && old.isNotEmpty()) throw failed("The phone doesn't let farhand add to this password.")
        val (all, cursor) = insertText(old, field.textSelectionStart, field.textSelectionEnd, text)
        val done = field.performAction(
            AccessibilityAction.ACTION_SET_TEXT.id,
            Bundle().apply { putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, all) },
        )
        if (!done) throw failed("The phone doesn't let farhand type in this field.")
        field.performAction(
            AccessibilityAction.ACTION_SET_SELECTION.id,
            Bundle().apply {
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, cursor)
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, cursor)
            },
        )
    }

    private fun failed(text: String) = BackendException(BackendException.Kind.Failed, text)
}

/** [old] with [new] in place of the selection, and where the cursor is then. -1 means no selection. */
internal fun insertText(old: String, start: Int, end: Int, new: String): Pair<String, Int> {
    val from = minOf(start, end)
    val to = maxOf(start, end)
    if (from < 0 || to > old.length) return old + new to old.length + new.length
    return old.substring(0, from) + new + old.substring(to) to from + new.length
}
