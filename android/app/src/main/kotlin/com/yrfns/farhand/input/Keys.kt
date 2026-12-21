package com.yrfns.farhand.input

import android.view.KeyEvent

// The numbers that USB keyboards send (HID usage page 7), as in `crates/proto/src/keys.rs`.

object Usage {
    const val A = 0x04
    const val DIGIT_1 = 0x1E
    const val DIGIT_0 = 0x27
    const val ENTER = 0x28
    const val ESCAPE = 0x29
    const val BACKSPACE = 0x2A
    const val TAB = 0x2B
    const val SPACE = 0x2C
    const val F1 = 0x3A
    const val PRINT_SCREEN = 0x46
    const val HOME = 0x4A
    const val PAGE_UP = 0x4B
    const val DELETE = 0x4C
    const val END = 0x4D
    const val PAGE_DOWN = 0x4E
    const val RIGHT = 0x4F
    const val LEFT = 0x50
    const val DOWN = 0x51
    const val UP = 0x52
    const val CTRL = 0xE0
    const val SHIFT = 0xE1
    const val ALT = 0xE2
    const val META = 0xE3

    fun letter(letter: Char) = A + (letter - 'a')
}

/** A key and whether Shift goes with it, on a US keyboard. */
data class CharKey(val usage: Int, val shift: Boolean)

/**
 * The key that types `char` on a US keyboard, for shortcuts like Ctrl+C from a phone keyboard.
 * Null for a letter that has none.
 */
fun keyFor(char: Char): CharKey? = when (char) {
    in 'a'..'z' -> CharKey(Usage.letter(char), false)
    in 'A'..'Z' -> CharKey(Usage.letter(char.lowercaseChar()), true)
    in '1'..'9' -> CharKey(Usage.DIGIT_1 + (char - '1'), false)
    '0' -> CharKey(Usage.DIGIT_0, false)
    ' ' -> CharKey(Usage.SPACE, false)
    else -> PLAIN.indexOf(char).takeIf { it >= 0 }?.let { CharKey(PLAIN_USAGES[it], false) }
        ?: SHIFTED.indexOf(char).takeIf { it >= 0 }?.let { CharKey(SHIFTED_USAGES[it], true) }
}

private const val PLAIN = "-=[]\\;'`,./"
private val PLAIN_USAGES = intArrayOf(0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38)
private const val SHIFTED = "!@#$%^&*()_+{}|:\"~<>?"
private val SHIFTED_USAGES = IntArray(10) { Usage.DIGIT_1 + it } + PLAIN_USAGES

/** The place on a USB keyboard of one of Android's key codes, or null when it has none. */
fun usageOf(keyCode: Int): Int? = when (keyCode) {
    in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z -> Usage.A + (keyCode - KeyEvent.KEYCODE_A)
    in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9 -> Usage.DIGIT_1 + (keyCode - KeyEvent.KEYCODE_1)
    in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> Usage.F1 + (keyCode - KeyEvent.KEYCODE_F1)
    in KeyEvent.KEYCODE_NUMPAD_1..KeyEvent.KEYCODE_NUMPAD_9 -> 0x59 + (keyCode - KeyEvent.KEYCODE_NUMPAD_1)
    else -> OTHERS[keyCode]
}

private val OTHERS = mapOf(
    KeyEvent.KEYCODE_0 to Usage.DIGIT_0,
    KeyEvent.KEYCODE_ENTER to Usage.ENTER,
    KeyEvent.KEYCODE_ESCAPE to Usage.ESCAPE,
    KeyEvent.KEYCODE_DEL to Usage.BACKSPACE,
    KeyEvent.KEYCODE_TAB to Usage.TAB,
    KeyEvent.KEYCODE_SPACE to Usage.SPACE,
    KeyEvent.KEYCODE_MINUS to 0x2D,
    KeyEvent.KEYCODE_EQUALS to 0x2E,
    KeyEvent.KEYCODE_LEFT_BRACKET to 0x2F,
    KeyEvent.KEYCODE_RIGHT_BRACKET to 0x30,
    KeyEvent.KEYCODE_BACKSLASH to 0x31,
    KeyEvent.KEYCODE_SEMICOLON to 0x33,
    KeyEvent.KEYCODE_APOSTROPHE to 0x34,
    KeyEvent.KEYCODE_GRAVE to 0x35,
    KeyEvent.KEYCODE_COMMA to 0x36,
    KeyEvent.KEYCODE_PERIOD to 0x37,
    KeyEvent.KEYCODE_SLASH to 0x38,
    KeyEvent.KEYCODE_CAPS_LOCK to 0x39,
    KeyEvent.KEYCODE_SYSRQ to Usage.PRINT_SCREEN,
    KeyEvent.KEYCODE_SCROLL_LOCK to 0x47,
    KeyEvent.KEYCODE_BREAK to 0x48,
    KeyEvent.KEYCODE_INSERT to 0x49,
    KeyEvent.KEYCODE_MOVE_HOME to Usage.HOME,
    KeyEvent.KEYCODE_PAGE_UP to Usage.PAGE_UP,
    KeyEvent.KEYCODE_FORWARD_DEL to Usage.DELETE,
    KeyEvent.KEYCODE_MOVE_END to Usage.END,
    KeyEvent.KEYCODE_PAGE_DOWN to Usage.PAGE_DOWN,
    KeyEvent.KEYCODE_DPAD_RIGHT to Usage.RIGHT,
    KeyEvent.KEYCODE_DPAD_LEFT to Usage.LEFT,
    KeyEvent.KEYCODE_DPAD_DOWN to Usage.DOWN,
    KeyEvent.KEYCODE_DPAD_UP to Usage.UP,
    KeyEvent.KEYCODE_NUM_LOCK to 0x53,
    KeyEvent.KEYCODE_NUMPAD_DIVIDE to 0x54,
    KeyEvent.KEYCODE_NUMPAD_MULTIPLY to 0x55,
    KeyEvent.KEYCODE_NUMPAD_SUBTRACT to 0x56,
    KeyEvent.KEYCODE_NUMPAD_ADD to 0x57,
    KeyEvent.KEYCODE_NUMPAD_ENTER to 0x58,
    KeyEvent.KEYCODE_NUMPAD_0 to 0x62,
    KeyEvent.KEYCODE_NUMPAD_DOT to 0x63,
    KeyEvent.KEYCODE_MENU to 0x65,
    KeyEvent.KEYCODE_CTRL_LEFT to Usage.CTRL,
    KeyEvent.KEYCODE_SHIFT_LEFT to Usage.SHIFT,
    KeyEvent.KEYCODE_ALT_LEFT to Usage.ALT,
    KeyEvent.KEYCODE_META_LEFT to Usage.META,
    KeyEvent.KEYCODE_CTRL_RIGHT to 0xE4,
    KeyEvent.KEYCODE_SHIFT_RIGHT to 0xE5,
    KeyEvent.KEYCODE_ALT_RIGHT to 0xE6,
    KeyEvent.KEYCODE_META_RIGHT to 0xE7,
)

/**
 * The key a hardware keyboard sent. Android calls the extra key beside the left Shift of European
 * keyboards a second backslash, which only its scan code (Linux `KEY_102ND`) tells apart.
 */
fun usageOf(keyCode: Int, scanCode: Int): Int? = if (scanCode == SCAN_102ND) 0x64 else usageOf(keyCode)

private const val SCAN_102ND = 86
