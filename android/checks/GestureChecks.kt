package com.yrfns.farhand.checks

import com.yrfns.farhand.checks.viewer.check
import com.yrfns.farhand.checks.viewer.finish
import com.yrfns.farhand.checks.viewer.holds
import com.yrfns.farhand.checks.viewer.same
import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.input.DirectReader
import com.yrfns.farhand.input.Finger
import com.yrfns.farhand.input.GestureSizes
import com.yrfns.farhand.input.Hands
import com.yrfns.farhand.input.RawReader
import com.yrfns.farhand.input.TouchReader
import com.yrfns.farhand.input.Touches
import com.yrfns.farhand.input.TrackpadReader
import com.yrfns.farhand.input.pointerGain
import kotlin.math.roundToInt
import kotlin.random.Random

/** Writes down what a gesture did. The picture covers x from 0 to 1000. */
private class Log(override var zoomed: Boolean = false) : Hands {
    val did = mutableListOf<String>()
    val down = mutableSetOf<PointerButton>()
    val touching = mutableSetOf<Int>()
    var movedX = 0f

    override fun pointerTo(x: Float, y: Float) { did += "to ${x.roundToInt()},${y.roundToInt()}" }
    override fun pointerBy(dx: Float, dy: Float) {
        movedX += dx
        if (did.lastOrNull() != "by") did += "by"
    }
    override fun button(button: PointerButton, down: Boolean) {
        holds(if (down) this.down.add(button) else this.down.remove(button), "$button twice $down")
        did += (if (down) "+" else "-") + button
    }
    override fun scroll(dx: Float, dy: Float) { did += "scroll ${dx.roundToInt()},${dy.roundToInt()}" }
    override fun touch(id: Int, phase: TouchPhase, x: Float, y: Float) {
        when (phase) {
            TouchPhase.Down -> holds(touching.add(id), "finger $id down twice")
            TouchPhase.Move -> holds(id in touching, "finger $id moved but isn't down")
            TouchPhase.Up, TouchPhase.Cancel -> holds(touching.remove(id), "finger $id up twice")
        }
        did += "$phase $id"
    }
    override fun switchScreen(step: Int) { did += "screen $step" }
    override fun holds(x: Float, y: Float) = x in 0f..1000f
    override fun zoom(factor: Float, x: Float, y: Float) { if (did.lastOrNull() != "zoom") did += "zoom" }
    override fun pan(dx: Float, dy: Float) = Unit
    override fun resetView() { did += "reset" }
    override fun feel() { did += "feel" }
}

/** Fingers with a clock. The view's alarm goes off when its time comes. */
private class Glass(val reader: TouchReader) {
    var now = 1_000L
    private val fingers = linkedMapOf<Int, Finger>()

    fun wait(millis: Long): Glass {
        val until = now + millis
        while (true) {
            val alarm = reader.alarm?.takeIf { it <= until } ?: break
            now = maxOf(now, alarm)
            reader.timeUp(now)
        }
        now = until
        return this
    }

    fun down(id: Int, x: Int, y: Int = 500): Glass {
        fingers[id] = Finger(id, x.toFloat(), y.toFloat())
        return tell(TouchPhase.Down, id)
    }

    fun move(vararg to: Pair<Int, Pair<Int, Int>>, over: Long = 100, steps: Int = 10): Glass {
        val from = fingers.toMap()
        for (step in 1..steps) {
            wait(over / steps)
            for ((id, at) in to) {
                val f = from.getValue(id)
                val part = step.toFloat() / steps
                fingers[id] = Finger(id, f.x + (at.first - f.x) * part, f.y + (at.second - f.y) * part)
            }
            tell(TouchPhase.Move, to.first().first)
        }
        return this
    }

    fun up(id: Int): Glass {
        tell(TouchPhase.Up, id)
        fingers.remove(id)
        return this
    }

    fun cancel(): Glass {
        tell(TouchPhase.Cancel, fingers.keys.firstOrNull() ?: 0)
        fingers.clear()
        return this
    }

    fun tap(x: Int) = down(0, x).wait(50).up(0)
    fun pairTap() = down(0, 300).wait(10).down(1, 500).wait(50).up(1).wait(10).up(0)

    private fun tell(phase: TouchPhase, id: Int): Glass {
        reader.touch(Touches(phase, now, id, fingers.values.toList()))
        return this
    }
}

private val sizes = GestureSizes(1f)
private const val CLICK = "+Left -Left"
private const val RIGHT = "+Right -Right"

private fun direct(name: String, expected: String, act: Glass.() -> Unit) = run("direct: $name", expected, Log(), act) {
    DirectReader(sizes, it)
}

private fun trackpad(name: String, expected: String, zoomed: Boolean = false, act: Glass.() -> Unit) =
    run("trackpad: $name", expected, Log(zoomed), act) { TrackpadReader(sizes, it) }

private fun raw(name: String, expected: String, act: Glass.() -> Unit) = run("touch: $name", expected, Log(), act) {
    RawReader(it)
}

private fun run(name: String, expected: String, log: Log, act: Glass.() -> Unit, reader: (Hands) -> TouchReader) =
    check(name) {
        Glass(reader(log)).act()
        same(expected, log.did.joinToString(" "))
        holds(log.down.isEmpty(), "still holds ${log.down}")
    }

fun main() {
    directChecks()
    trackpadChecks()
    rawChecks()
    randomChecks()
    finish()
}

private fun directChecks() {
    direct("a tap clicks where the finger is", "to 100,500 $CLICK") { tap(100) }
    direct("a double tap clicks one place", "to 100,500 $CLICK to 100,500 $CLICK") { tap(100).wait(100).tap(112) }
    direct("two far taps click two places", "to 100,500 $CLICK to 200,500 $CLICK") { tap(100).wait(100).tap(200) }
    direct("two slow taps click two places", "to 100,500 $CLICK to 112,500 $CLICK") { tap(100).wait(900).tap(112) }
    direct("a tap beside the picture does nothing", "") { tap(1200) }
    direct("a long press is the right button", "to 100,500 $RIGHT feel") { down(0, 100).wait(700).up(0) }
    direct("a long press that moves on stays one", "to 100,500 $RIGHT feel") {
        down(0, 100).wait(700).move(0 to (300 to 500)).up(0)
    }
    check("direct: a drag starts where the finger landed") {
        val log = Log()
        Glass(DirectReader(sizes, log)).down(0, 100).move(0 to (300 to 600)).up(0)
        same(listOf("to 100,500", "+Left"), log.did.take(2))
        same(listOf("to 300,600", "-Left"), log.did.takeLast(2))
        same(1, log.did.count { it == "+Left" })
    }
    direct("a flick is a whole drag", "to 100,500 +Left to 300,500 -Left") {
        down(0, 100).move(0 to (300 to 500), over = 20).up(0)
    }
    direct("a drag that is taken away lets go", "to 100,500 +Left to 300,500 -Left") {
        down(0, 100).wait(80).move(0 to (300 to 500), steps = 1).cancel()
    }
    direct("an uneven pinch never clicks", "zoom") {
        down(0, 300).move(0 to (290 to 500), over = 20).down(1, 500).move(0 to (100 to 500), 1 to (700 to 500)).up(0).up(1)
    }
    check("direct: two fingers scroll what they are on") {
        val log = Log()
        Glass(DirectReader(sizes, log)).down(0, 300).down(1, 400).move(0 to (300 to 140), 1 to (400 to 140)).up(1).up(0)
        same("to 350,500", log.did.first())
        holds(log.did.drop(1).all { it == "scroll 0,1" }, "scrolls down when fingers go up: ${log.did}")
    }
    direct("a second finger doesn't stop a drag", "to 100,500 +Left to 200,500 to 200,500 -Left") {
        down(0, 100).wait(80).move(0 to (200 to 500), steps = 1).down(1, 600).up(1).up(0)
    }
    direct("two fingers twice show the whole picture", "reset") { pairTap().wait(100).pairTap() }
    direct("two fingers once do nothing", "") { pairTap().wait(900).pairTap() }
    direct("three fingers to the left show the next screen", "screen 1") {
        down(0, 600).down(1, 700).down(2, 800).move(0 to (400 to 500), 1 to (500 to 500), 2 to (600 to 500))
            .up(0).up(1).up(2)
    }
    direct("three fingers to the right show the one before", "screen -1") {
        down(0, 200).down(1, 300).down(2, 400).move(0 to (400 to 500), 1 to (500 to 500), 2 to (600 to 500))
            .up(0).up(1).up(2)
    }
    direct("the finger left over from a pair does nothing", "zoom to 100,500 $CLICK") {
        down(0, 300).down(1, 500).move(1 to (900 to 500)).up(1).move(0 to (100 to 500)).up(0).wait(500).tap(100)
    }
}

private fun trackpadChecks() {
    trackpad("a tap clicks", CLICK) { tap(100).wait(500) }
    trackpad("a double tap clicks twice", "$CLICK $CLICK") { tap(100).wait(80).tap(400).wait(500) }
    trackpad("a finger moves the pointer", "by") { down(0, 100).move(0 to (300 to 500)).up(0).wait(500) }
    trackpad("a tap and a hold drags", "+Left by -Left") {
        tap(100).wait(80).down(0, 100).move(0 to (300 to 500)).up(0).wait(500)
    }
    trackpad("a resting finger does nothing", "") { down(0, 100).wait(900).up(0).wait(500) }
    trackpad("two fingers are the right button", RIGHT) { pairTap().wait(500) }
    trackpad("zoomed, the right button waits for a second tap", RIGHT, zoomed = true) { pairTap().wait(500) }
    trackpad("zoomed, two fingers twice show the whole picture", "reset", zoomed = true) {
        pairTap().wait(100).pairTap().wait(900)
    }
    check("trackpad: scrolling leaves the pointer where it is") {
        val log = Log()
        Glass(TrackpadReader(sizes, log)).down(0, 300).down(1, 400).move(0 to (300 to 860), 1 to (400 to 860)).up(1).up(0)
        holds(log.did.isNotEmpty() && log.did.all { it == "scroll 0,-1" }, "${log.did}")
    }
    trackpad("a pinch zooms", "zoom") {
        down(0, 400).down(1, 500).move(0 to (200 to 500), 1 to (700 to 500)).up(0).up(1).wait(500)
    }
    trackpad("a button held by a tap is let go when touch is taken away", CLICK) { tap(100).wait(50).down(0, 100).cancel() }
    check("trackpad: a changed mode lets go at once") {
        val log = Log()
        val glass = Glass(TrackpadReader(sizes, log)).tap(100)
        glass.reader.stop()
        same(null, glass.reader.alarm)
        holds(log.down.isEmpty(), "still down")
    }
    check("trackpad: a fast finger goes further than a slow one") {
        val slow = Log()
        val fast = Log()
        Glass(TrackpadReader(sizes, slow)).down(0, 100).move(0 to (300 to 500), over = 2_000).up(0)
        Glass(TrackpadReader(sizes, fast)).down(0, 100).move(0 to (300 to 500), over = 50).up(0)
        holds(fast.movedX > slow.movedX * 2, "fast ${fast.movedX}, slow ${slow.movedX}")
        holds(slow.movedX in 100f..200f, "slow ${slow.movedX}")
        holds((0..100).map { pointerGain(it / 10f) }.zipWithNext().all { (a, b) -> b >= a }, "gain must never fall")
    }
}

private fun rawChecks() {
    raw("fingers go through as they are", "Down 0 Down 1 ${"Move 0 Move 1 ".repeat(10)}Up 0 Up 1") {
        down(0, 100).down(1, 200).move(0 to (300 to 500), 1 to (400 to 500)).up(0).up(1)
    }
    raw("a finger that rests isn't sent again", "Down 0 Down 1 ${"Move 0 ".repeat(10)}Up 1 Up 0") {
        down(0, 100).down(1, 200).move(0 to (300 to 500)).up(1).up(0)
    }
    raw("a finger from beside the picture stays out", "Down 1 Up 1") {
        down(0, 1500).down(1, 200).move(0 to (300 to 500)).up(0).up(1)
    }
    raw("a touch that is taken away is cancelled", "Down 0 Down 1 Cancel 0 Cancel 1") {
        down(0, 100).down(1, 200).cancel()
    }
}

/** However fingers dance, nothing stays pressed and nothing is pressed twice. */
private fun randomChecks() {
    val readers = listOf<(Hands) -> TouchReader>({ DirectReader(sizes, it) }, { TrackpadReader(sizes, it) }, { RawReader(it) })
    for ((mode, make) in readers.withIndex()) check("random fingers in mode $mode") {
        val random = Random(7)
        repeat(3_000) {
            val log = Log(zoomed = random.nextBoolean())
            val glass = Glass(make(log))
            val on = mutableSetOf<Int>()
            repeat(random.nextInt(1, 25)) {
                when (random.nextInt(4)) {
                    0 -> (0..4).firstOrNull { it !in on }?.let { on += it; glass.down(it, random.nextInt(-100, 1100)) }
                    1 -> on.randomOrNull(random)?.let { on -= it; glass.up(it) }
                    2 -> on.randomOrNull(random)?.let {
                        glass.move(it to (random.nextInt(1100) to random.nextInt(1100)), over = random.nextLong(300))
                    }
                    else -> glass.wait(random.nextLong(600))
                }
            }
            when (random.nextInt(3)) {
                0 -> on.toList().forEach { glass.up(it) }
                1 -> if (on.isNotEmpty()) glass.cancel()
                else -> glass.reader.stop()
            }
            glass.wait(2_000)
            holds(log.down.isEmpty(), "still holds ${log.down} after ${log.did}")
            holds(log.touching.isEmpty(), "fingers left: ${log.touching}")
        }
    }
}
