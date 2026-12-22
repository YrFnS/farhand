package com.yrfns.farhand.input

import android.os.Bundle
import android.text.Editable
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.CompletionInfo
import android.view.inputmethod.CorrectionInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.SurroundingText
import android.view.inputmethod.TextAttribute

/**
 * The phone's keyboard, typing into a [Typing] of its own in place of a text field. The view under it has no
 * text of its own, so everything a keyboard may ask is answered from there.
 */
class RemoteInputConnection(
    private val view: View,
    private val writers: Writers,
    private val target: TypingTarget,
    private val changed: () -> Unit,
) : BaseInputConnection(view, true) {
    private val manager = view.context.getSystemService(InputMethodManager::class.java)
    private val typing = writers.connect()
    private var batches = 0
    private var closed = false

    /** Never used: what would write into it is answered below. */
    private val nothing = Editable.Factory.getInstance().newEditable("")

    override fun getEditable(): Editable = nothing

    /** Another connection has this one's place by now, or none has. */
    override fun closeConnection() {
        closed = true
        super.closeConnection()
    }

    override fun beginBatchEdit(): Boolean {
        batches++
        return true
    }

    override fun endBatchEdit(): Boolean {
        if (batches > 0) batches--
        if (batches == 0) tell()
        return batches > 0
    }

    override fun commitText(text: CharSequence?, newCursorPosition: Int) = edit { commit(text?.toString().orEmpty()) }

    override fun commitText(text: CharSequence, newCursorPosition: Int, textAttribute: TextAttribute?) =
        commitText(text, newCursorPosition)

    override fun setComposingText(text: CharSequence?, newCursorPosition: Int) =
        edit { compose(text?.toString().orEmpty()) }

    override fun setComposingText(text: CharSequence, newCursorPosition: Int, textAttribute: TextAttribute?) =
        setComposingText(text, newCursorPosition)

    override fun setComposingRegion(start: Int, end: Int) = edit { recompose(start, end) }

    override fun setComposingRegion(start: Int, end: Int, textAttribute: TextAttribute?) =
        setComposingRegion(start, end)

    /** Android calls this at the end too, when this one doesn't write any more. */
    override fun finishComposingText(): Boolean {
        typing.finish()
        if (batches == 0) tell()
        return true
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int) = edit {
        delete(beforeLength)
        repeat(afterLength.coerceIn(0, MOST_AFTER)) { target.key(Usage.DELETE) }
    }

    override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean {
        val finished = typing.text.dropLast(typing.composing.length)
        val known = minOf(beforeLength.coerceAtLeast(0), finished.codePointCount(0, finished.length))
        val units = finished.length - finished.offsetByCodePoints(finished.length, -known)
        return deleteSurroundingText(units + beforeLength - known, afterLength)
    }

    override fun replaceText(
        start: Int,
        end: Int,
        text: CharSequence,
        newCursorPosition: Int,
        textAttribute: TextAttribute?,
    ) = edit { replace(start, end, text.toString()) }

    /** The cursor can't be put anywhere but at the end, which is where it is. */
    override fun setSelection(start: Int, end: Int) = edit { finish() }

    override fun getTextBeforeCursor(length: Int, flags: Int): CharSequence = typing.text.takeLast(length.coerceAtLeast(0))
    override fun getSurroundingText(beforeLength: Int, afterLength: Int, flags: Int): SurroundingText {
        val before = getTextBeforeCursor(beforeLength, flags)
        return SurroundingText(before, before.length, before.length, typing.text.length - before.length)
    }

    override fun getTextAfterCursor(length: Int, flags: Int): CharSequence = ""
    override fun getSelectedText(flags: Int): CharSequence? = null
    override fun getCursorCapsMode(reqModes: Int): Int = 0

    override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText =
        ExtractedText().apply {
            text = typing.text
            selectionStart = typing.text.length
            selectionEnd = typing.text.length
            partialStartOffset = -1
            partialEndOffset = -1
        }

    override fun commitCompletion(text: CompletionInfo?) = false
    override fun commitCorrection(correctionInfo: CorrectionInfo?) = false
    override fun performContextMenuAction(id: Int) = false
    override fun performPrivateCommand(action: String?, data: Bundle?) = false

    /** The Enter key of keyboards that call it Send or Done. */
    override fun performEditorAction(actionCode: Int) = edit { type("\n") }

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        val usage = usageOf(event.keyCode)
        if (event.action != KeyEvent.ACTION_DOWN || usage == null) return usage != null
        when (usage) {
            Usage.BACKSPACE -> if (target.modified) press(usage) else edit { backspace() }
            Usage.ENTER -> edit { type("\n") }
            // A keyboard that types with key events, like some for terminals.
            else -> {
                val letter = event.unicodeChar
                if (letter != 0 && !event.isCtrlPressed && !event.isAltPressed) {
                    edit { type(String(Character.toChars(letter))) }
                } else {
                    press(usage)
                }
            }
        }
        return true
    }

    private fun press(usage: Int) {
        edit { finish() }
        typing.forget()
        target.key(usage)
        tell()
    }

    /** Runs an edit, and starts the keyboard afresh when a shortcut took its letters away. */
    private fun edit(change: Typing.() -> Unit): Boolean {
        writers.writes(typing)
        val before = typing.shortcuts
        typing.change()
        // Only then: a new start makes keyboards finish their word, which comes through here too.
        if (typing.shortcuts != before) manager.restartInput(view)
        if (batches == 0) tell()
        return true
    }

    private fun tell() {
        val end = typing.text.length
        val from = typing.composingFrom
        if (!closed) manager.updateSelection(view, end, end, from ?: -1, if (from == null) -1 else end)
        changed()
    }

    private companion object {
        const val MOST_AFTER = 50
    }
}
