package com.yrfns.farhand.input

/** Where typed text goes. */
interface TypingTarget {
    fun text(text: String)
    fun key(usage: Int)
    /** Whether Ctrl or another modifier waits for a key. */
    val modified: Boolean
}

/**
 * What the phone's keyboard believes it is editing. Keyboards write words that aren't finished,
 * take words back to correct them and delete what they wrote. The other device only gets finished
 * text and the backspaces that a correction needs, so it works with every language and app.
 *
 * `text` is the end of what was typed; the cursor is always behind it. What stood in the other
 * device's field before isn't known here.
 */
class Typing(private val target: TypingTarget) {
    var text = ""
        private set
    /** Where the unfinished part starts, or null when there is none. */
    var composingFrom: Int? = null
        private set
    /** What of `text` the other device has. */
    private var sent = ""

    /** How many letters went into shortcuts, so that whoever writes here can tell. */
    var shortcuts = 0
        private set

    val composing: String get() = composingFrom?.let { text.substring(it) }.orEmpty()

    fun compose(new: String) {
        if (target.modified && new.isNotEmpty()) return shortcut(new)
        val from = composingFrom ?: text.length
        text = text.substring(0, from) + new
        composingFrom = if (new.isEmpty()) null else from
        send()
    }

    fun commit(new: String) {
        if (target.modified && new.isNotEmpty()) return shortcut(new)
        text = text.substring(0, composingFrom ?: text.length) + new
        composingFrom = null
        send()
    }

    /** A key that types, behind whatever isn't finished yet. */
    fun type(letter: String) {
        finish()
        commit(letter)
    }

    fun finish() {
        composingFrom = null
        send()
    }

    /** The keyboard takes back what it wrote, to change it. Only the end can be. */
    fun recompose(start: Int, end: Int) {
        val from = minOf(start, end)
        if (maxOf(start, end) != text.length || from !in 0 until text.length) return finish()
        composingFrom = from
        send()
    }

    /** The keyboard writes over something in the middle, as spelling helpers do. */
    fun replace(start: Int, end: Int, new: String) {
        finish()
        val from = minOf(start, end).coerceIn(0, text.length)
        val to = maxOf(start, end).coerceIn(0, text.length)
        text = text.substring(0, from) + new + text.substring(to)
        send()
    }

    /** Deletes behind the finished part, in UTF-16 units as keyboards count. */
    fun delete(units: Int) {
        if (units <= 0) return
        val unfinished = composing
        val finished = text.substring(0, text.length - unfinished.length)
        var from = maxOf(0, finished.length - units)
        if (from in 1 until finished.length && finished[from].isLowSurrogate()) from--
        val unknown = units - finished.length
        text = finished.substring(0, from) + unfinished
        composingFrom = if (unfinished.isEmpty()) null else from
        send()
        repeat(unknown.coerceIn(0, MOST_UNKNOWN)) { target.key(Usage.BACKSPACE) }
    }

    /** The backspace key, which takes one letter wherever it is. */
    fun backspace() {
        if (text.isEmpty()) return target.key(Usage.BACKSPACE)
        text = text.dropLast(lastLetter(text))
        composingFrom = composingFrom?.takeIf { it < text.length }
        send()
    }

    /** The cursor over there moved or something else was pressed. */
    fun forget() {
        text = ""
        sent = ""
        composingFrom = null
    }

    private fun shortcut(new: String) {
        // A keyboard that composes sends the whole word again; the last letter is the new one.
        shortcuts++
        finish()
        val letter = new.last()
        val key = keyFor(letter)
        forget()
        when {
            letter == '\n' -> target.key(Usage.ENTER)
            key != null -> target.key(key.usage)
            else -> target.text(letter.toString())
        }
    }

    private fun send() {
        val from = composingFrom
        val finished = if (from == null) text else text.substring(0, from)
        // The word is being corrected. It stays over there until the new one is ready.
        if (from != null && sent.startsWith(finished)) return
        var same = sent.commonPrefixWith(finished).length
        if (same in 1 until sent.length && sent[same].isLowSurrogate()) same--
        repeat(sent.codePointCount(same, sent.length)) { target.key(Usage.BACKSPACE) }
        put(finished.substring(same))
        sent = finished
        trim()
    }

    private fun put(new: String) {
        var start = 0
        for ((at, char) in new.withIndex()) {
            val key = if (char == '\n') Usage.ENTER else if (char == '\t') Usage.TAB else continue
            if (at > start) target.text(new.substring(start, at))
            target.key(key)
            start = at + 1
        }
        if (start < new.length) target.text(new.substring(start))
    }

    /** Nothing typed is kept for longer than a correction needs it. */
    private fun trim() {
        val line = maxOf(sent.lastIndexOf('\n') + 1, sent.length - KEPT)
        if (line <= 0 || !text.startsWith(sent)) return
        val cut = if (line < sent.length && sent[line].isLowSurrogate()) line + 1 else line
        sent = sent.substring(cut)
        text = text.substring(cut)
        composingFrom = composingFrom?.minus(cut)
    }

    private fun lastLetter(text: String) =
        if (text.length > 1 && text.last().isLowSurrogate() && text[text.length - 2].isHighSurrogate()) 2 else 1

    private companion object {
        const val KEPT = 200
        /** A keyboard that asks for more isn't asking about what it typed. */
        const val MOST_UNKNOWN = 50
    }
}
