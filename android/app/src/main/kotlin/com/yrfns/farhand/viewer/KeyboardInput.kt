package com.yrfns.farhand.viewer

import android.content.Context
import android.text.InputType
import android.view.InputDevice
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import com.yrfns.farhand.input.RemoteInputConnection
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.input.Typing
import com.yrfns.farhand.input.TypingTarget
import com.yrfns.farhand.input.Usage
import com.yrfns.farhand.input.usageOf

/**
 * Everything typed: on the phone's keyboard, which writes into this view as if it were a text
 * field, and on real keyboards. It has the focus for as long as the viewer shows.
 */
class KeyboardInput(
    context: Context,
    private val link: ViewerLink,
    val sticky: StickyKeys,
    /** The word that isn't finished yet, to show it on this phone. */
    private val unfinished: (String) -> Unit,
) : View(context), TypingTarget {
    private val typing = Typing(this)
    private val held = mutableSetOf<Int>()
    private var connection: RemoteInputConnection? = null

    /** The phone's keyboard is wanted. Without this Android would bring it up by itself. */
    var writing = false

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        defaultFocusHighlightEnabled = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    override val modified get() = sticky.active

    override fun text(text: String) = link.input { text(text) }

    override fun key(usage: Int) = sticky.press(usage)

    override fun onCheckIsTextEditor() = writing

    override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
        if (!writing) return null
        // No suggestions: what is typed goes to shells and passwords too. The keyboard must not
        // learn from it either. Languages that need to compose still do.
        info.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE
        info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_FULLSCREEN or
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        // Android also comes here by itself, as when another window was in front. An unfinished
        // word stays where it was typed then, like in any text field.
        connection?.replaced()
        typing.finish()
        typing.forget()
        unfinished("")
        info.initialSelStart = 0
        info.initialSelEnd = 0
        return RemoteInputConnection(this, typing, this) { unfinished(typing.composing) }.also { connection = it }
    }

    /** Sends what isn't finished and starts anew: the cursor over there went elsewhere. */
    fun startOver() {
        if (typing.text.isEmpty()) return
        typing.finish()
        typing.forget()
        unfinished("")
        context.getSystemService(InputMethodManager::class.java).restartInput(this)
    }

    /** A key of the row above the keyboard. */
    fun press(usage: Int, vararg with: com.yrfns.farhand.input.Modifier) {
        if (usage != Usage.BACKSPACE) startOver()
        sticky.press(usage, *with)
    }

    /** A real keyboard. False leaves the key to Android: volume, power and its own buttons. */
    fun hardware(event: KeyEvent): Boolean {
        // Android turns the back button of a mouse into this as well, and so sends it twice.
        if (event.isFromSource(InputDevice.SOURCE_MOUSE) && event.keyCode in MOUSE_KEYS) return true
        val usage = usageOf(event.keyCode, event.scanCode) ?: return false
        if (event.action == KeyEvent.ACTION_DOWN) {
            if (held.add(usage)) startOver()
            // A held key comes again and again. The other device knows whether it needs that.
            link.input { key(usage, true) }
        } else if (held.remove(usage)) {
            link.input { key(usage, false) }
        }
        return true
    }

    /** Android sends no more key events once another window is in front, not even for held keys. */
    fun letGo() {
        held.forEach { usage -> link.input { key(usage, false) } }
        held.clear()
    }

    private companion object {
        val MOUSE_KEYS = setOf(KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_FORWARD)
    }
}
