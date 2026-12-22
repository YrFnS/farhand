package com.yrfns.farhand.checks.viewer

import com.yrfns.farhand.input.CharKey
import com.yrfns.farhand.input.Modifier
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.input.Typing
import com.yrfns.farhand.input.TypingTarget
import com.yrfns.farhand.input.Usage
import com.yrfns.farhand.input.Writers
import com.yrfns.farhand.input.keyFor
import com.yrfns.farhand.input.usageOf
import java.io.File
import kotlin.random.Random

fun main() {
    keyTable()
    stickyKeys()
    typing()
    connections()
    finish()
}

/** The names and numbers of `keys.rs`, so that a key added there and not here fails. */
private fun keyTable() {
    val rust = File(System.getProperty("repo"), "crates/proto/src/keys.rs").readText()
    val named = Regex("""([A-Z0-9_]+) = 0x([0-9A-F]{2})""").findAll(rust)
        .associate { it.groupValues[1] to it.groupValues[2].toInt(16) }
    check("the key table reads keys.rs") { holds(named.size > 100, "only ${named.size} keys") }
    check("every key of keys.rs has a key code, and none is made up") {
        val here = (0..400).mapNotNull { usageOf(it) } + usageOf(0, 86)!!
        same(emptyMap(), named.filterValues { it !in here })
        same(emptyList(), here.filter { it !in named.values })
        same(here.size, here.toSet().size, "one key code for each key;")
    }
    check("letters, digits and signs have the right numbers") {
        same(named["C"], usageOf(31))
        same(named["DIGIT_0"], usageOf(7))
        same(named["DIGIT_9"], usageOf(16))
        same(named["BACKSPACE"], usageOf(67))
        same(named["DELETE"], usageOf(112))
        same(named["HOME"], usageOf(122))
        same(null, usageOf(3), "Android's Home button;")
        same(CharKey(named.getValue("C"), false), keyFor('c'))
        same(CharKey(named.getValue("C"), true), keyFor('C'))
        same(CharKey(named.getValue("EQUAL"), true), keyFor('+'))
        same(CharKey(named.getValue("SLASH"), true), keyFor('?'))
        same(CharKey(named.getValue("DIGIT_0"), true), keyFor(')'))
        same(CharKey(named.getValue("BACKQUOTE"), true), keyFor('~'))
        same(null, keyFor('ش'))
        for (code in 32..126) holds(keyFor(code.toChar()) != null, "no key types ${code.toChar()}")
    }
}

private class Board {
    val did = mutableListOf<String>()
    val down = mutableSetOf<Int>()
    val keys = StickyKeys { usage, pressed ->
        holds(if (pressed) down.add(usage) else down.remove(usage), "$usage twice $pressed")
        did += (if (pressed) "+" else "-") + name(usage)
    }

    private fun name(usage: Int) = Modifier.entries.firstOrNull { it.usage == usage }?.name ?: ('a' + usage - Usage.A).toString()

    fun expect(what: String) = same(what, did.joinToString(" "))
}

private const val C = Usage.A + 2

private fun stickyKeys() {
    check("a tapped modifier goes with the next key only") {
        Board().apply {
            keys.tap(Modifier.Ctrl, 0)
            expect("")
            keys.press(C)
            keys.press(C)
            expect("+Ctrl +c -c -Ctrl +c -c")
        }
    }
    check("two modifiers go together") {
        Board().apply {
            keys.tap(Modifier.Ctrl, 0)
            keys.tap(Modifier.Shift, 100)
            keys.press(C)
            expect("+Ctrl +Shift +c -c -Shift -Ctrl")
        }
    }
    check("a second tap later takes it back") {
        Board().apply {
            keys.tap(Modifier.Alt, 0)
            keys.tap(Modifier.Alt, 2_000)
            keys.press(C)
            expect("+c -c")
        }
    }
    check("a double tap holds it until the next tap") {
        Board().apply {
            keys.tap(Modifier.Alt, 0)
            keys.tap(Modifier.Alt, 200)
            same(StickyKeys.State.Locked, keys.state(Modifier.Alt))
            keys.press(C)
            keys.press(C, Modifier.Alt)
            keys.tap(Modifier.Alt, 2_000)
            expect("+Alt +c -c +c -c -Alt")
            holds(!keys.active, "still on")
        }
    }
    check("a shortcut brings its own modifier once") {
        Board().apply {
            keys.tap(Modifier.Ctrl, 0)
            keys.press(C, Modifier.Ctrl)
            expect("+Ctrl +c -c -Ctrl")
        }
    }
    check("a click takes the modifier with it") {
        Board().apply {
            keys.tap(Modifier.Ctrl, 0)
            keys.buttonDown()
            expect("+Ctrl")
            keys.buttonUp()
            keys.buttonDown()
            keys.buttonUp()
            expect("+Ctrl -Ctrl")
        }
    }
    check("random taps never leave a modifier down") {
        val random = Random(3)
        repeat(2_000) {
            val board = Board()
            var now = 0L
            repeat(30) {
                now += random.nextLong(600)
                when (random.nextInt(4)) {
                    0, 1 -> board.keys.tap(Modifier.entries.random(random), now)
                    2 -> board.keys.press(C, *Modifier.entries.filter { random.nextBoolean() }.toTypedArray())
                    else -> { board.keys.buttonDown(); board.keys.buttonUp() }
                }
            }
            Modifier.entries.forEach { while (board.keys.state(it) != StickyKeys.State.Off) { now += 1_000; board.keys.tap(it, now) } }
            holds(board.down.isEmpty(), "left ${board.down}")
        }
    }
}

/** A text field at the other end that starts with some text of its own. */
private class Field(before: String = "") : TypingTarget {
    var text = before
    val keys = mutableListOf<Int>()
    override var modified = false
    var backspaces = 0

    override fun text(text: String) {
        holds(text.isNotEmpty(), "empty text")
        this.text += text
    }

    override fun key(usage: Int) {
        when (usage) {
            Usage.BACKSPACE -> {
                backspaces++
                if (text.isNotEmpty()) text = text.substring(0, text.offsetByCodePoints(text.length, -1))
            }
            Usage.ENTER -> text += "\n"
            Usage.TAB -> text += "\t"
            else -> keys += usage
        }
    }
}

private fun typed(name: String, expected: String, backspaces: Int, before: String = "", act: Typing.(Field) -> Unit) =
    check("typing: $name") {
        val field = Field(before)
        Typing(field).act(field)
        same(expected, field.text)
        same(backspaces, field.backspaces, "backspaces:")
    }

private fun typing() {
    typed("letters one by one", "hi", 0) { commit("h"); commit("i") }
    typed("a word waits until it is finished", "", 0) { compose("h"); compose("he"); compose("hel") }
    typed("a composed word goes once", "hello ", 0) { compose("hel"); compose("hello"); commit("hello "); finish() }
    typed("a composed word that is just finished", "hello", 0) { compose("hello"); finish(); finish() }
    typed("a corrected word", "the cat", 0) { compose("teh"); commit("the"); commit(" "); compose("cat"); finish() }
    typed("Arabic", "مرحبا بك", 0) { compose("مر"); compose("مرحبا"); commit("مرحبا"); commit(" "); commit("بك") }
    typed("Arabic with marks", "سلامٌ", 0) { commit("س"); commit("ل"); commit("ا"); commit("م"); commit("ٌ") }
    typed("deleting an unfinished word stays here", "", 0) { compose("ab"); compose("a"); compose("") }
    typed("a word taken back and changed", "good cats", 1) {
        commit("good "); commit("cat"); recompose(5, 8); compose("cats"); commit("cats"); delete(1); commit("s")
    }
    typed("taking a word back sends nothing until it changes", "cat", 0) { commit("cat"); recompose(0, 3); finish() }
    typed("a word taken back and replaced", "dog", 3) { commit("cat"); recompose(0, 3); commit("dog") }
    typed("only the changed end is typed again", "their", 2) { commit("there"); recompose(0, 5); commit("their") }
    typed("backspace behind our own text", "ca", 1) { commit("cat"); backspace() }
    typed("backspace into text that was there", "ol", 1, before = "old") { backspace() }
    typed("a keyboard deleting text it doesn't know", "o", 2, before = "old") { delete(2) }
    typed("a keyboard deleting ours and more", "ol", 3, before = "old") { commit("ab"); delete(3) }
    typed("deleting around an unfinished word", "ac", 1) { commit("ab"); compose("c"); delete(1); finish() }
    typed("Enter behind an unfinished word", "word\n", 0) { compose("word"); type("\n") }
    typed("an emoji is one letter", "a", 1) { commit("a😀"); backspace() }
    typed("half an emoji takes all of it", "a", 1) { commit("a😀"); delete(1) }
    typed("one emoji for another", "😁", 1) { commit("😀"); recompose(0, 2); commit("😁") }
    typed("lines and tabs are keys", "a\nb\tc", 0) { commit("a\nb\tc") }
    typed("backspace after a click elsewhere", "olda", 1, before = "old") { commit("ab"); forget(); backspace() }
    typed("a spelling helper changing a word in the middle", "the cat sat", 10) {
        commit("teh cat sat"); compose(""); replace(0, 3, "the")
    }
    typed("a spelling helper that counts wrongly", "ab", 0) { commit("a"); replace(5, 9, "b") }
    check("typing: a long text keeps only its end") {
        val field = Field()
        val typing = Typing(field)
        repeat(1_000) { typing.commit("wörd ") }
        same("wörd ".repeat(1_000), field.text)
        holds(typing.text.length <= 200, "keeps ${typing.text.length}")
        same(0, field.backspaces)
    }
    check("typing: Ctrl and a letter is a key") {
        val field = Field()
        val typing = Typing(field)
        field.modified = true
        typing.commit("c")
        typing.compose("C")
        same(listOf(Usage.letter('c'), Usage.letter('c')), field.keys)
        same("", field.text)
        same(2, typing.shortcuts)
        // Keyboards do this whenever they start anew. If it counted, they would start for ever.
        typing.finish()
        typing.compose("")
        same(2, typing.shortcuts)
    }
    check("typing: Ctrl in the middle of a word sends the word first") {
        val field = Field()
        val typing = Typing(field)
        typing.compose("wor")
        field.modified = true
        typing.compose("wors")
        same("wor", field.text)
        same(listOf(Usage.letter('s')), field.keys)
    }
    check("typing: whatever a keyboard does, the other end has the same text") {
        val random = Random(11)
        val pieces = listOf("a", "b", "سلام", "😀", "é", " ", "word", "\n", "ab😀c")
        repeat(5_000) {
            val field = Field()
            val typing = Typing(field)
            var mine = ""
            var from: Int? = null
            repeat(25) {
                val piece = pieces.random(random)
                when (random.nextInt(6)) {
                    0 -> { mine = mine.substring(0, from ?: mine.length) + piece; from = null; typing.commit(piece) }
                    1, 2 -> { val at = from ?: mine.length; mine = mine.substring(0, at) + piece; from = at; typing.compose(piece) }
                    3 -> { from = null; typing.finish() }
                    4 -> if (mine.isNotEmpty() && typing.text.isNotEmpty()) {
                        mine = mine.substring(0, mine.offsetByCodePoints(mine.length, -1))
                        from = from?.takeIf { it < mine.length }
                        typing.backspace()
                    }
                    else -> if (typing.text.isNotEmpty()) {
                        val back = random.nextInt(1, typing.text.length + 1)
                        val end = typing.text.length
                        if (!typing.text[end - back].isLowSurrogate()) { from = mine.length - back; typing.recompose(end - back, end) }
                    }
                }
            }
            typing.finish()
            same(mine, field.text)
        }
    }
}

private fun connections() {
    check("a connection that Android asks for and drops changes nothing") {
        val field = Field()
        val writers = Writers(field)
        val used = writers.connect()
        fun write(act: Typing.() -> Unit) {
            writers.writes(used)
            used.act()
        }
        write { commit("a ") }
        write { compose("wo") }
        writers.connect()
        write { compose("wor") }
        write { commit("word") }
        same("a word", field.text)
        same(used, writers.typing)
    }
    check("a new connection starts behind the word that the old one left") {
        val field = Field()
        val writers = Writers(field)
        val old = writers.connect()
        writers.writes(old)
        old.compose("wor")
        val new = writers.connect()
        writers.writes(new)
        new.commit("ld")
        old.finish()
        same("world", field.text)
        same("ld", writers.typing.text)
    }
}
