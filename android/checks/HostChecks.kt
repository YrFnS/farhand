package com.yrfns.farhand.checks.host

import android.view.KeyEvent
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.host.AnnexB
import com.yrfns.farhand.host.ClipboardReading
import com.yrfns.farhand.host.Clips
import com.yrfns.farhand.host.CopyButton
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.HostStatus
import com.yrfns.farhand.host.KeyTable
import com.yrfns.farhand.host.Keys
import com.yrfns.farhand.host.Level
import com.yrfns.farhand.host.Pace
import com.yrfns.farhand.host.Problems
import com.yrfns.farhand.host.Quiet
import com.yrfns.farhand.host.Size
import com.yrfns.farhand.host.Way
import com.yrfns.farhand.host.fit
import com.yrfns.farhand.host.fitSupported
import com.yrfns.farhand.host.insertText
import java.io.File
import java.nio.ByteBuffer
import kotlin.io.path.createTempDirectory
import kotlin.math.abs
import kotlin.random.Random

// The phone's own logic, away from the phone. HelperChecks.kt has the helper.

fun main() {
    sizes()
    pictures()
    keyboard()
    pacing()
    small()
    report()
    levels()
}

private fun levels() {
    val basic = HostStatus(
        screen = Way.App, asksFirst = true, sound = Way.None, touch = Way.App,
        clipboard = ClipboardReading.WhileOpen, canShowNotice = true,
    )
    check("control is basic without a computer, and full only with the helper for all of it") {
        same(basic.level, Level.Basic)
        same(basic.copy(asksFirst = false).level, Level.Basic)
        same(basic.copy(screen = Way.Helper, sound = Way.Helper).level, Level.Basic)
        same(basic.copy(screen = Way.Helper, touch = Way.Helper).level, Level.Full)
    }
    check("without the notice or a hand nothing controls the phone, helper or not") {
        same(basic.copy(touch = Way.None).level, Level.Off)
        same(basic.copy(canShowNotice = false).level, Level.Off)
        same(basic.copy(screen = Way.Helper, touch = Way.Helper, canShowNotice = false).level, Level.Off)
    }
    check("what a viewer is told to tap is what the phone's screen says") {
        val main = File(System.getProperty("repo"), "android/app/src/main")
        val titles = File(main, "res/values/host_strings.xml").readText()
        for ((name, file) in listOf("notice" to "PhoneBackend", "touch" to "PhoneInput", "sound" to "PhoneMedia")) {
            val title = Regex("name=\"host_step_$name\">([^<]+)<").find(titles)!!.groupValues[1]
            val told = File(main, "kotlin/com/yrfns/farhand/host/$file.kt").readText()
            check("tap \\\"$title\\\"" in told) { "$file doesn't say $title" }
        }
    }
}

private fun report() {
    check("a problem that repeats takes one place, and old ones make room") {
        val problems = Problems()
        same(problems.last, null)
        same(problems.add(0, "touch", "first"), true)
        same(problems.add(1_000, "touch", "first"), false)
        same(problems.lines(), listOf("1970-01-01T00:00:01Z touch: first (2 times)"))
        repeat(100) { problems.add(0, "touch", "number $it") }
        same(problems.lines().size to problems.last, 20 to "number 99")
    }
    check("a report names an error and never repeats its words") {
        val error = IllegalStateException("typed: hunter2", java.io.IOException("copied: hunter2"))
        val texts = listOf(HostReport.describe(error), HostReport.trace(error))
        check(texts.all { "IllegalStateException" in it && "IOException" in it }) { "$texts" }
        check(texts.none { "hunter2" in it }) { "$texts" }
    }
}

private fun sizes() {
    check("a screen keeps its own size without a box") {
        same(fit(Size(1080, 2400), null, 2, 2), Size(1080, 2400))
    }
    check("a screen is never made larger") {
        same(fit(Size(1080, 2400), Size(4000, 4000), 2, 2), Size(1080, 2400))
    }
    check("a tall screen fits in a wide box") {
        same(fit(Size(1080, 2400), Size(1920, 1080), 2, 2), Size(486, 1080))
    }
    check("sizes stay in the box, in the shape and in the encoder's steps") {
        val random = Random(1)
        repeat(20_000) {
            val screen = Size(random.nextInt(320, 4000), random.nextInt(320, 4000))
            val box = Size(random.nextInt(200, 4000), random.nextInt(200, 4000))
            val step = listOf(1, 2, 8, 16).random(random)
            val size = fit(screen, box, step, step)
            check(size.width % 2 == 0 && size.height % 2 == 0)
            check(size.width % step == 0 && size.height % step == 0)
            check(size.width in 2..box.width.coerceAtLeast(16) && size.height in 2..box.height.coerceAtLeast(16))
            val scale = minOf(1.0, box.width.toDouble() / screen.width, box.height.toDouble() / screen.height)
            check(abs(size.width - screen.width * scale) <= maxOf(step, 2)) { "$screen in $box: $size" }
            check(abs(size.height - screen.height * scale) <= maxOf(step, 2)) { "$screen in $box: $size" }
        }
    }
    check("an encoder's limits are met, or there is no size") {
        val size = fitSupported(Size(1440, 3200), 16, 16) { it.height <= 1920 && it.width <= 1088 }
        check(size != null && size.height in 1700..1920) { "$size" }
        same(fitSupported(Size(1440, 3200), 2, 2) { false }, null)
    }
}

private fun bytes(vararg values: Int) = ByteBuffer.wrap(ByteArray(values.size) { values[it].toByte() })

private fun pictures() {
    val h264 = bytes(0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 9, 9)
    check("H.264 with its parameter sets") { same(AnnexB.hasHeaders(h264, Codec.H264), true) }
    check("H.264 without them") {
        same(AnnexB.hasHeaders(bytes(0, 0, 0, 1, 0x65, 9, 9), Codec.H264), false)
        // One of two is not enough, and sets after the picture are too late.
        same(AnnexB.hasHeaders(bytes(0, 0, 1, 0x67, 1, 0, 0, 1, 0x65, 9), Codec.H264), false)
        same(AnnexB.hasHeaders(bytes(0, 0, 1, 0x65, 9, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x68, 1), Codec.H264), false)
    }
    check("a delimiter before the parameter sets") {
        val data = bytes(0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x27, 1, 0, 0, 0, 1, 0x28, 1, 0, 0, 0, 1, 0x25, 1)
        same(AnnexB.hasHeaders(data, Codec.H264), true)
    }
    check("HEVC") {
        val sets = intArrayOf(0, 0, 0, 1, 0x40, 1, 7, 0, 0, 0, 1, 0x42, 1, 7, 0, 0, 0, 1, 0x44, 1, 7)
        same(AnnexB.hasHeaders(bytes(*sets, 0, 0, 0, 1, 0x26, 1, 9), Codec.Hevc), true)
        same(AnnexB.hasHeaders(bytes(0, 0, 0, 1, 0x26, 1, 9), Codec.Hevc), false)
    }
    check("only what is between position and limit counts") {
        val data = h264.duplicate()
        data.position(13)
        same(AnnexB.hasHeaders(data, Codec.H264), false)
        same(data.position(), 13)
    }
    check("odd ends") {
        for (codec in Codec.entries) {
            same(AnnexB.hasHeaders(bytes(), codec), false)
            same(AnnexB.hasHeaders(bytes(0, 0, 0, 1), codec), false)
            same(AnnexB.hasHeaders(bytes(0, 0, 0, 0, 0, 0), codec), false)
        }
    }
    check("the encoder's own headers are joined in order") {
        val sps = bytes(0, 0, 0, 1, 0x67, 1)
        val pps = bytes(0, 0, 0, 1, 0x68, 2)
        same(AnnexB.join(listOf(sps, pps))?.toList(), (sps.array() + pps.array()).toList())
        same(sps.position(), 0)
        same(AnnexB.join(emptyList()), null)
        // The form that MP4 files use.
        same(AnnexB.join(listOf(bytes(1, 0x64, 0, 0x28, 0xff, 0xe1))), null)
    }
}

private fun keyboard() {
    check("every key of the protocol has an Android key") {
        val source = File(System.getProperty("repo"), "crates/proto/src/keys.rs").readText()
        val named = Regex("([A-Z][A-Z0-9_]*) = 0x([0-9A-F]{2})").findAll(source)
            .associate { it.groupValues[1] to it.groupValues[2].toInt(16) }
        check(named.size > 100) { "read only ${named.size} keys" }
        val missing = named.filter { KeyTable.keyCode(it.value) == null }
        check(missing.isEmpty()) { "missing: ${missing.keys}" }
        // Two places on a keyboard share a code only where Android has one.
        val twice = named.entries.groupBy { KeyTable.keyCode(it.value) }.values.filter { it.size > 1 }
        same(twice.map { keys -> keys.map { it.key }.toSet() }, listOf(setOf("BACKSLASH", "INTL_BACKSLASH")))
        same(KeyTable.keyCode(named.getValue("Z")), KeyEvent.KEYCODE_Z)
        same(KeyTable.keyCode(named.getValue("DIGIT_9")), KeyEvent.KEYCODE_9)
        same(KeyTable.keyCode(named.getValue("F12")), KeyEvent.KEYCODE_F12)
        same(KeyTable.keyCode(named.getValue("NUMPAD_9")), KeyEvent.KEYCODE_NUMPAD_9)
        same(KeyTable.keyCode(named.getValue("DELETE")), KeyEvent.KEYCODE_FORWARD_DEL)
        same(KeyTable.keyCode(named.getValue("HOME")), KeyEvent.KEYCODE_MOVE_HOME)
    }
    check("no other number is a key") {
        val known = (0..0xFFFF).filter { KeyTable.keyCode(it) != null }
        check(known.all { it in 0x04..0x65 || it in 0xE0..0xE7 }) { "$known" }
        same(KeyTable.keyCode(-1), null)
    }
    check("modifiers come with each key") {
        val keys = Keys()
        keys.press(0xE1, true, 1)
        keys.press(0xE4, true, 2)
        val stroke = checkNotNull(keys.press(0x04, true, 3))
        val wanted = KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON or KeyEvent.META_CTRL_ON or
            KeyEvent.META_CTRL_RIGHT_ON or KeyEvent.META_NUM_LOCK_ON
        same(stroke.meta, wanted)
        same(keys.press(0xE1, false, 4)?.meta, wanted and (KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON).inv())
    }
    check("a held key repeats, and its up knows its down") {
        val keys = Keys()
        same(keys.press(0x04, true, 7)?.repeat, 0)
        same(keys.press(0x04, true, 9)?.repeat, 1)
        val up = checkNotNull(keys.press(0x04, false, 11))
        same(up.downAt to up.down, 7L to false)
        same(keys.press(0x04, false, 12), null)
    }
    check("Caps Lock stays on until it is pressed again") {
        val keys = Keys()
        val caps = KeyEvent.META_CAPS_LOCK_ON
        fun tap(usage: Int) = checkNotNull(keys.press(usage, true, 0)).also { keys.press(usage, false, 0) }
        tap(0x39)
        same(tap(0x04).meta and caps, caps)
        tap(0x39)
        same(tap(0x04).meta and caps, 0)
    }
    check("release lifts all, and nothing twice") {
        val keys = Keys()
        for (usage in listOf(0xE0, 0x04, 0x05)) keys.press(usage, true, 0)
        val ups = keys.releaseAll()
        same(ups.map { it.keyCode }, listOf(KeyEvent.KEYCODE_B, KeyEvent.KEYCODE_A, KeyEvent.KEYCODE_CTRL_LEFT))
        check(ups.none { it.down })
        same(keys.releaseAll(), emptyList<Any>())
    }
    check("a flood of keys ends somewhere") {
        val keys = Keys()
        (0x04..0x65).forEach { keys.press(it, true, 0) }
        check(keys.releaseAll().size <= 32)
    }
}

private fun small() {
    check("typing goes where the cursor is") {
        same(insertText("hello", 5, 5, "!"), "hello!" to 6)
        same(insertText("hello", 1, 4, "a"), "hao" to 2)
        same(insertText("hello", 4, 1, "a"), "hao" to 2)
        same(insertText("hello", -1, -1, "a"), "helloa" to 6)
        same(insertText("hi", 9, 12, "a"), "hia" to 3)
    }
    check("a press of Copy is told from other presses") {
        val names = listOf("Copy", "Cut")
        same(CopyButton.isCopy(listOf("copy "), names), true)
        same(CopyButton.isCopy(listOf(null, "Cut"), names), true)
        same(CopyButton.isCopy(listOf("Copy that", null, ""), names), false)
    }
    check("silence is left out after a while, and sound never") {
        val quiet = Quiet()
        val silence = ByteBuffer.allocateDirect(3840)
        val sound = ByteBuffer.allocateDirect(3840).also { it.put(3839, 1) }
        same((1..Quiet.ENOUGH).any { quiet.skip(silence) }, false)
        same(quiet.skip(silence), true)
        same(quiet.skip(sound), false)
        same(quiet.skip(silence), false)
        same(silence.position() to silence.limit(), 0 to 3840)
    }
    check("half a picture is none") {
        same(Clips.readUpTo(ByteArray(200_000).inputStream(), 200_000)?.size, 200_000)
        same(Clips.readUpTo(ByteArray(200_001).inputStream(), 200_000), null)
        same(Clips.isPng(ByteArray(20)), false)
    }
    check("as many files can be pasted as the core takes in") {
        val most = Regex("const MOST_FILES: usize = (\\d+);")
            .find(File(System.getProperty("repo"), "crates/core/src/files/copied.rs").readText())!!.groupValues[1].toInt()
        val folder = createTempDirectory("farhand-clip").toFile()
        try {
            File(folder, "trip/day 1").mkdirs()
            val alone = File(folder, "alone").apply { createNewFile() }
            repeat(most - 1) { File(folder, "trip/day 1/$it").createNewFile() }
            same(Clips.filesIn(listOf(alone.path, File(folder, "trip").path)).size, most)
        } finally {
            folder.deleteRecursively()
        }
    }
}

private fun pacing() {
    /** A screen and an encoder in made-up time. [lag]: pictures it keeps until later ones come. */
    class Lab(fps: Int, val encodeNanos: Long, val lag: Int = 0) {
        val pace = Pace(fps)
        var now = 1_000_000_000L
        var arrived = 0L
        var arrivedNanos = 0L
        val inside = ArrayDeque<Pair<Long, Long>>()
        val out = ArrayList<Pair<Long, Long>>()
        val seen = HashMap<Long, Long>()
        val stamps = ArrayList<Long>()
        val draws: Int get() = stamps.size

        fun screen() { arrived++; arrivedNanos = now }

        fun run(millis: Long, key: Boolean = false, paused: Boolean = false) {
            var wanted = key
            repeat(millis.toInt()) {
                now += 1_000_000
                if (inside.size > lag && now - inside.first().second >= encodeNanos) {
                    val (stamp, _) = inside.removeFirst()
                    out += seen.getValue(stamp) to now
                    pace.came(stamp, now)
                }
                when (pace.next(arrived, now, wanted, paused)) {
                    Pace.Next.Draw -> {
                        val stamp = pace.draw(arrived, arrivedNanos, now, wanted)
                        wanted = false
                        stamps += stamp
                        seen[stamp] = arrived
                        inside += stamp to now
                    }
                    is Pace.Next.Rest, Pace.Next.Take -> Unit
                    Pace.Next.Stuck -> error("stuck")
                }
            }
        }
    }
    check("nothing is encoded before the screen has shown something") {
        same(Lab(60, 5_000_000).apply { run(500, key = true) }.draws, 0)
    }
    check("a still screen is encoded once, and once more for a key frame") {
        val lab = Lab(60, 5_000_000)
        lab.screen()
        lab.run(3_000)
        same(lab.draws, 1)
        lab.run(3_000, key = true)
        same(lab.draws to lab.out.map { it.first }, 2 to listOf(1L, 1L))
        check(lab.stamps[1] > lab.stamps[0] + 2_000_000_000) { "an old time on a new key frame" }
    }
    check("the last picture before the screen goes still is never lost, paused or slow") {
        val random = Random(4)
        repeat(500) {
            val lab = Lab(listOf(30, 60, 120).random(random), random.nextLong(1, 40) * 1_000_000)
            repeat(30) {
                if (random.nextInt(3) > 0) lab.screen()
                lab.run(random.nextLong(1, 30), paused = random.nextInt(4) == 0)
            }
            lab.run(300)
            same(lab.out.lastOrNull()?.first ?: 0L, lab.arrived)
            check(lab.stamps.zipWithNext().all { (a, b) -> b > a })
        }
    }
    check("a fast screen is held to the pace that was asked for") {
        val lab = Lab(60, 2_000_000)
        repeat(1_000) {
            if (it % 8 == 0) lab.screen()
            lab.run(1)
        }
        check(lab.draws in 55..68) { "${lab.draws} pictures in a second" }
    }
    check("an encoder that keeps some pictures is found out") {
        for (lag in 1..3) {
            val lab = Lab(60, 5_000_000, lag)
            lab.screen()
            lab.run(2_000)
            same(lab.out.map { it.first }, listOf(1L))
            same(lab.draws, lag + 1)
            // From then on it gets each picture as it comes, and the last one out at the end.
            repeat(60) { lab.screen(); lab.run(16) }
            check(lab.draws >= 55) { "${lab.draws} pictures in a second" }
            lab.run(1_000)
            same(lab.out.last().first, lab.arrived)
        }
    }
    check("a slow encoder is not taken for one that keeps pictures") {
        val lab = Lab(60, 90_000_000)
        lab.screen()
        lab.run(1_000)
        same(lab.inside.size, 0)
        repeat(300) { lab.screen(); lab.run(10) }
        check(lab.inside.size <= 2) { "${lab.inside.size} pictures wait in it" }
    }
    check("an encoder that gives nothing is given up on") {
        val lab = Lab(60, Long.MAX_VALUE)
        lab.screen()
        same(refuses<IllegalStateException> { lab.run(5_000) }.message, "stuck")
        same(lab.draws, Pace.MOST_INSIDE)
    }
}
