package com.yrfns.farhand.input

/**
 * The keyboard's connections, each with what it believes it is editing. The newest isn't always the
 * one that types: while Android binds the keyboard it may ask for another connection, drop that one
 * without a word and go on with the one before. So whoever writes is the one.
 */
class Writers(private val target: TypingTarget) {
    /** What the connection that wrote last is editing. */
    var typing = Typing(target)
        private set

    /** For a new connection. The others stay as they are until it writes. */
    fun connect() = Typing(target)

    fun writes(by: Typing) {
        if (by === typing) return
        // An unfinished word stays where it was typed, like in any text field.
        typing.finish()
        typing = by
    }
}
