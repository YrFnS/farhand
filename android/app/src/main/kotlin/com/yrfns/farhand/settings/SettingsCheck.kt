package com.yrfns.farhand.settings

// The limits of what can be typed into the settings. Each returns the value, or null when the
// text is no good. The core checks again.

fun checkName(text: String): String? =
    text.trim().takeIf { name -> name.length in 1..64 && name.none { it.isISOControl() } }

/** Phones let an app listen on these only. */
fun checkPort(text: String): Int? = readNumber(text)?.takeIf { it in 1024..65535 }

fun checkNumber(text: String, range: IntRange): Int? = readNumber(text)?.takeIf { it in range }

/** One address a line, each `https://` and a host. */
fun checkRelays(text: String): List<String>? {
    val lines = text.lines().map { it.trim() }.filter { it.isNotEmpty() }
    return lines.takeIf { it.isNotEmpty() && it.all(RELAY::matches) }?.distinct()
}

/** The digits of a pairing code, however they were typed. */
fun checkCode(text: String): String? =
    text.filter { !it.isWhitespace() && it != '-' }
        .takeIf { code -> code.length == CODE_LENGTH && code.all { it.isDigit() } }
        ?.map { it.digitToInt() }?.joinToString("")

/** Arabic digits count as well. */
private fun readNumber(text: String): Int? {
    val digits = text.trim()
    if (digits.isEmpty() || digits.length > 9 || !digits.all { it.isDigit() }) return null
    return digits.map { it.digitToInt() }.joinToString("").toInt()
}

private const val CODE_LENGTH = 8
private val RELAY = Regex("""https://[A-Za-z0-9.-]+(:\d{1,5})?/?|https://\[[0-9A-Fa-f:]+](:\d{1,5})?/?""")
