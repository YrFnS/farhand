package com.yrfns.farhand.host

import android.view.KeyEvent

/** From a key's number on a USB keyboard (HID page 7) to Android's. */
internal object KeyTable {
    /** A mouse's Forward button. No viewer can send it as a key, whose numbers are shorter. */
    const val FORWARD = 0xC0225

    private val special = mapOf(
        0x28 to KeyEvent.KEYCODE_ENTER,
        0x29 to KeyEvent.KEYCODE_ESCAPE,
        0x2A to KeyEvent.KEYCODE_DEL,
        0x2B to KeyEvent.KEYCODE_TAB,
        0x2C to KeyEvent.KEYCODE_SPACE,
        0x2D to KeyEvent.KEYCODE_MINUS,
        0x2E to KeyEvent.KEYCODE_EQUALS,
        0x2F to KeyEvent.KEYCODE_LEFT_BRACKET,
        0x30 to KeyEvent.KEYCODE_RIGHT_BRACKET,
        0x31 to KeyEvent.KEYCODE_BACKSLASH,
        0x33 to KeyEvent.KEYCODE_SEMICOLON,
        0x34 to KeyEvent.KEYCODE_APOSTROPHE,
        0x35 to KeyEvent.KEYCODE_GRAVE,
        0x36 to KeyEvent.KEYCODE_COMMA,
        0x37 to KeyEvent.KEYCODE_PERIOD,
        0x38 to KeyEvent.KEYCODE_SLASH,
        0x39 to KeyEvent.KEYCODE_CAPS_LOCK,
        0x46 to KeyEvent.KEYCODE_SYSRQ,
        0x47 to KeyEvent.KEYCODE_SCROLL_LOCK,
        0x48 to KeyEvent.KEYCODE_BREAK,
        0x49 to KeyEvent.KEYCODE_INSERT,
        // Android's KEYCODE_HOME is the home button.
        0x4A to KeyEvent.KEYCODE_MOVE_HOME,
        0x4B to KeyEvent.KEYCODE_PAGE_UP,
        0x4C to KeyEvent.KEYCODE_FORWARD_DEL,
        0x4D to KeyEvent.KEYCODE_MOVE_END,
        0x4E to KeyEvent.KEYCODE_PAGE_DOWN,
        0x4F to KeyEvent.KEYCODE_DPAD_RIGHT,
        0x50 to KeyEvent.KEYCODE_DPAD_LEFT,
        0x51 to KeyEvent.KEYCODE_DPAD_DOWN,
        0x52 to KeyEvent.KEYCODE_DPAD_UP,
        0x53 to KeyEvent.KEYCODE_NUM_LOCK,
        0x54 to KeyEvent.KEYCODE_NUMPAD_DIVIDE,
        0x55 to KeyEvent.KEYCODE_NUMPAD_MULTIPLY,
        0x56 to KeyEvent.KEYCODE_NUMPAD_SUBTRACT,
        0x57 to KeyEvent.KEYCODE_NUMPAD_ADD,
        0x58 to KeyEvent.KEYCODE_NUMPAD_ENTER,
        0x62 to KeyEvent.KEYCODE_NUMPAD_0,
        0x63 to KeyEvent.KEYCODE_NUMPAD_DOT,
        // The key between left Shift and Z. Android calls it this too.
        0x64 to KeyEvent.KEYCODE_BACKSLASH,
        0x65 to KeyEvent.KEYCODE_MENU,
        0xE0 to KeyEvent.KEYCODE_CTRL_LEFT,
        0xE1 to KeyEvent.KEYCODE_SHIFT_LEFT,
        0xE2 to KeyEvent.KEYCODE_ALT_LEFT,
        0xE3 to KeyEvent.KEYCODE_META_LEFT,
        0xE4 to KeyEvent.KEYCODE_CTRL_RIGHT,
        0xE5 to KeyEvent.KEYCODE_SHIFT_RIGHT,
        0xE6 to KeyEvent.KEYCODE_ALT_RIGHT,
        0xE7 to KeyEvent.KEYCODE_META_RIGHT,
        FORWARD to KeyEvent.KEYCODE_FORWARD,
    )

    /** Android's key code, or null for a key it has no name for. */
    fun keyCode(usage: Int): Int? = when (usage) {
        in 0x04..0x1D -> KeyEvent.KEYCODE_A + (usage - 0x04)
        in 0x1E..0x26 -> KeyEvent.KEYCODE_1 + (usage - 0x1E)
        0x27 -> KeyEvent.KEYCODE_0
        in 0x3A..0x45 -> KeyEvent.KEYCODE_F1 + (usage - 0x3A)
        in 0x59..0x61 -> KeyEvent.KEYCODE_NUMPAD_1 + (usage - 0x59)
        else -> special[usage]
    }

    /** What holding this key adds to the others, in Android's own bits. */
    fun modifier(usage: Int): Int = when (usage) {
        0xE0 -> KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON
        0xE1 -> KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
        0xE2 -> KeyEvent.META_ALT_ON or KeyEvent.META_ALT_LEFT_ON
        0xE3 -> KeyEvent.META_META_ON or KeyEvent.META_META_LEFT_ON
        0xE4 -> KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_RIGHT_ON
        0xE5 -> KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_RIGHT_ON
        0xE6 -> KeyEvent.META_ALT_ON or KeyEvent.META_ALT_RIGHT_ON
        0xE7 -> KeyEvent.META_META_ON or KeyEvent.META_META_RIGHT_ON
        else -> 0
    }
}

/** One key going down or up, in Android's terms. `downAt` pairs an up with its down. */
internal data class KeyStroke(
    val keyCode: Int,
    val down: Boolean,
    val meta: Int,
    val repeat: Int,
    val downAt: Long,
)

/**
 * Which keys are held. An injected key carries the state of Shift, Ctrl and
 * the locks with it, because Android doesn't work it out for injected ones.
 */
internal class Keys {
    private class Held(val downAt: Long, var repeat: Int)

    private val held = LinkedHashMap<Int, Held>()
    private var locks = KeyEvent.META_NUM_LOCK_ON

    /** Null for a key Android doesn't know, and for an up without its down. */
    fun press(usage: Int, down: Boolean, now: Long): KeyStroke? {
        val code = KeyTable.keyCode(usage) ?: return null
        if (!down) {
            val was = held.remove(usage) ?: return null
            return KeyStroke(code, false, meta(), 0, was.downAt)
        }
        val before = held[usage]
        if (before != null) {
            before.repeat++
            return KeyStroke(code, true, meta(), before.repeat, before.downAt)
        }
        if (held.size >= MOST_HELD) return null
        held[usage] = Held(now, 0)
        when (code) {
            KeyEvent.KEYCODE_CAPS_LOCK -> locks = locks xor KeyEvent.META_CAPS_LOCK_ON
            KeyEvent.KEYCODE_NUM_LOCK -> locks = locks xor KeyEvent.META_NUM_LOCK_ON
        }
        return KeyStroke(code, true, meta(), 0, now)
    }

    /** An up for each held key, the last one pressed first. */
    fun releaseAll(): List<KeyStroke> =
        held.keys.reversed().mapNotNull { press(it, down = false, now = 0) }

    private fun meta(): Int = held.keys.fold(locks) { all, usage -> all or KeyTable.modifier(usage) }

    private companion object {
        /** More than hands can hold. A viewer that sends more is broken. */
        const val MOST_HELD = 32
    }
}
