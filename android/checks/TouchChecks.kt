package com.yrfns.farhand.checks.host

import android.view.MotionEvent
import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.helper.FingerSet
import com.yrfns.farhand.host.GestureChain
import com.yrfns.farhand.host.Hand
import com.yrfns.farhand.host.MouseHand
import com.yrfns.farhand.host.Size
import com.yrfns.farhand.host.WheelFinger
import kotlin.math.abs
import kotlin.random.Random

// Fingers and the mouse, on the way through accessibility gestures.

fun main() {
    gestures()
    mouse()
    fingers()
}

/**
 * The rules by which Android's MotionEventInjector goes on with a gesture, as
 * far as its source says: a gesture that continues must bring back each
 * finger that is down, where it was. Where a stroke ends is worked out as
 * Android's PathMeasure does it, and compared to the last bit.
 */
private class FakeInjector {
    val down = LinkedHashMap<Long, Pair<Float, Float>>()
    var taps = 0
    var most = 0

    private fun end(from: Float, to: Float): Float {
        val way = to - from
        return from + way
    }

    fun play(strokes: List<GestureChain.Stroke>) {
        check(strokes.isNotEmpty() && strokes.size <= 10) { "a gesture of ${strokes.size}" }
        same(strokes.map { it.finger }.toSet().size, strokes.size)
        same(strokes.filter { it.continues }.map { it.finger }.toSet(), down.keys.toSet())
        for (stroke in strokes) {
            if (stroke.continues) same(stroke.fromX to stroke.fromY, down[stroke.finger])
            down[stroke.finger] = end(stroke.fromX, stroke.toX) to end(stroke.fromY, stroke.toY)
        }
        most = maxOf(most, down.size)
        for (stroke in strokes) if (!stroke.more) {
            down.remove(stroke.finger)
            taps++
        }
    }
}

private fun GestureChain.drain(to: FakeInjector) {
    while (true) to.play(step().ifEmpty { return })
}

private fun gestures() {
    check("a drag is one finger all the way") {
        val chain = GestureChain()
        val phone = FakeInjector()
        chain.touch(0, TouchPhase.Down, 10f, 10f)
        phone.play(chain.step())
        same(chain.step(), emptyList<Any>())
        for (i in 1..50) {
            chain.touch(0, TouchPhase.Move, 10f + i, 10f)
            // Two in three moves come while Android is still busy.
            if (i % 3 == 0) phone.play(chain.step())
        }
        chain.touch(0, TouchPhase.Up, 0f, 0f)
        chain.drain(phone)
        same(phone.taps to phone.down.size, 1 to 0)
    }
    check("a tap that ends before Android was ready is still a tap") {
        val chain = GestureChain()
        chain.touch(3, TouchPhase.Down, 5f, 6f)
        chain.touch(3, TouchPhase.Up, 5f, 6f)
        val stroke = chain.step().single()
        same(stroke.continues to stroke.more, false to false)
        same(chain.step(), emptyList<Any>())
    }
    check("two quick taps are two taps and not two fingers") {
        for (ids in listOf(0 to 0, 0 to 1)) {
            val chain = GestureChain()
            val phone = FakeInjector()
            for (id in listOf(ids.first, ids.second)) {
                chain.touch(id, TouchPhase.Down, 5f, 6f)
                chain.touch(id, TouchPhase.Up, 5f, 6f)
            }
            chain.drain(phone)
            same(phone.taps to phone.most, 2 to 1)
        }
    }
    check("two fingers move together, and one can leave") {
        val chain = GestureChain()
        val phone = FakeInjector()
        chain.touch(1, TouchPhase.Down, 100f, 100f)
        phone.play(chain.step())
        chain.touch(2, TouchPhase.Down, 200f, 200f)
        same(chain.step().also(phone::play).map { it.continues }, listOf(true, false))
        chain.touch(2, TouchPhase.Move, 250f, 250f)
        // The finger that rests has to be there too.
        same(chain.step().also(phone::play).size, 2)
        chain.touch(1, TouchPhase.Up, 0f, 0f)
        chain.touch(2, TouchPhase.Move, 260f, 260f)
        phone.play(chain.step())
        same(phone.down.size to phone.most, 1 to 2)
        chain.liftAll()
        chain.drain(phone)
        same(phone.down.size, 0)
    }
    check("after a lost gesture the old fingers are forgotten") {
        val chain = GestureChain()
        chain.touch(1, TouchPhase.Down, 1f, 1f)
        chain.step()
        chain.lost()
        chain.touch(1, TouchPhase.Move, 2f, 2f)
        chain.touch(1, TouchPhase.Up, 2f, 2f)
        same(chain.step(), emptyList<Any>())
        chain.touch(1, TouchPhase.Down, 3f, 3f)
        same(chain.step().single().continues, false)
    }
    check("any mess of events makes gestures that Android takes") {
        val random = Random(7)
        repeat(300) {
            val chain = GestureChain()
            val phone = FakeInjector()
            repeat(400) {
                val phase = TouchPhase.entries.random(random)
                chain.touch(random.nextInt(14), phase, random.nextFloat() * 3_199, random.nextFloat() * 3_199)
                if (random.nextInt(4) == 0) chain.step().takeIf { it.isNotEmpty() }?.let(phone::play)
            }
            chain.liftAll()
            chain.drain(phone)
            same(phone.down.size, 0)
        }
    }
}

/** Writes down what a hand was asked to do. */
private class FakeHand : Hand {
    val did = ArrayList<String>()
    override fun finger(id: Int, phase: TouchPhase, x: Float, y: Float) {
        did += "$id $phase ${"%.2f %.2f".format(x, y)}"
    }
    override fun hover(x: Float, y: Float) { did += "hover" }
    override fun middle(down: Boolean, x: Float, y: Float) { did += "middle $down" }
    override fun forward(down: Boolean) { did += "forward $down" }
    override fun wheel(x: Float, y: Float, dx: Float, dy: Float) { did += "wheel $dx $dy" }
    override fun key(usage: Int, down: Boolean) { did += "key" }
    override fun text(text: String) { did += "text" }
    override fun system(key: SystemKey) { did += "$key" }
    override fun release() { did += "release" }
    override fun close() = Unit
}

private fun mouse() {
    class Table {
        val hand = FakeHand()
        var now = 0L
        val waiting = ArrayList<Pair<Long, () -> Unit>>()
        val mouse = MouseHand({ hand }, { Size(1000, 2000) }, { now }) { millis, job -> waiting += (now + millis) to job }
        fun pass(millis: Long) {
            now += millis
            waiting.filter { it.first <= now }.forEach { waiting.remove(it); it.second() }
        }
    }
    check("the left button is a finger") {
        Table().run {
            mouse.moveTo(0.1f, 0.2f)
            mouse.button(PointerButton.Left, true)
            mouse.button(PointerButton.Left, true)
            mouse.moveBy(100f, 200f)
            mouse.button(PointerButton.Left, false)
            mouse.button(PointerButton.Left, false)
            mouse.moveBy(-5000f, 9000f)
            same(hand.did, listOf("hover", "256 Down 0.10 0.20", "256 Move 0.20 0.30", "256 Up 0.20 0.30", "hover"))
            same(mouse.x to mouse.y, 0f to 1f)
        }
    }
    check("the right button is a long press, however short the click") {
        Table().run {
            mouse.button(PointerButton.Right, true)
            pass(30)
            mouse.button(PointerButton.Right, false)
            pass(500)
            same(hand.did, listOf("257 Down 0.50 0.50"))
            pass(200)
            same(hand.did.last(), "257 Up 0.50 0.50")
            mouse.button(PointerButton.Right, true)
            pass(2_000)
            mouse.button(PointerButton.Right, false)
            same(hand.did.size to waiting.size, 4 to 0)
        }
    }
    check("a late lift doesn't touch a newer press") {
        Table().run {
            mouse.button(PointerButton.Right, true)
            mouse.button(PointerButton.Right, false)
            mouse.forget()
            pass(100)
            mouse.button(PointerButton.Right, true)
            pass(600)
            same(hand.did, listOf("257 Down 0.50 0.50", "257 Down 0.50 0.50"))
        }
    }
    check("the other buttons") {
        Table().run {
            for (button in listOf(PointerButton.Back, PointerButton.Middle, PointerButton.Forward)) {
                mouse.button(button, true)
                mouse.button(button, false)
            }
            same(hand.did, listOf("Back", "middle true", "middle false", "forward true", "forward false"))
        }
    }
    check("the wheel swipes the other way, inside the screen, and lifts") {
        val random = Random(3)
        repeat(2_000) {
            val screen = Size(1080, 2400)
            var down = false
            var at = 0f to 0f
            var moved = 0f
            val wheel = WheelFinger { phase, x, y ->
                check(x in 80f..1000f && y in 190f..2210f) { "$x $y" }
                when (phase) {
                    TouchPhase.Down -> { check(!down); down = true }
                    TouchPhase.Move -> { check(down); moved += y - at.second }
                    TouchPhase.Up -> { check(down); down = false }
                    TouchPhase.Cancel -> error("never")
                }
                at = x to y
            }
            val atX = random.nextFloat() * 1080
            val atY = random.nextFloat() * 2400
            val turn = if (random.nextBoolean()) 190f else -190f
            repeat(20) { wheel.turn(atX, atY, 0f, turn, screen, 24f) }
            wheel.stop()
            wheel.stop()
            check(!down)
            // 20 notches move the content by 20 notches, wherever the pointer is.
            check(abs(moved + turn * 20) <= 24f * 20) { "moved $moved for ${turn * 20} from $atY" }
        }
    }
}

private fun fingers() {
    check("fingers have the actions that Android expects") {
        val set = FingerSet()
        val second = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
        same(set.touch(7, TouchPhase.Down, 1f, 1f)?.action, MotionEvent.ACTION_DOWN)
        same(set.touch(9, TouchPhase.Down, 2f, 2f)?.action, MotionEvent.ACTION_POINTER_DOWN or second)
        same(set.touch(7, TouchPhase.Move, 3f, 3f)?.fingers?.map { it.x }, listOf(3f, 2f))
        val up = set.touch(7, TouchPhase.Up, 3f, 3f)
        same(up?.action, MotionEvent.ACTION_POINTER_UP)
        same(up?.fingers?.size, 2)
        // The number that was given back goes to the next finger, in a new place in the list.
        val third = set.touch(8, TouchPhase.Down, 4f, 4f)
        same(third?.action, MotionEvent.ACTION_POINTER_DOWN or second)
        same(third?.fingers?.map { it.pointer }, listOf(1, 0))
        same(set.cancel()?.action, MotionEvent.ACTION_CANCEL)
        same(set.cancel(), null)
        same(set.touch(8, TouchPhase.Up, 0f, 0f), null)
    }
    check("any mess of touches keeps to Android's rules") {
        val random = Random(5)
        val set = FingerSet()
        var down = emptySet<Int>()
        repeat(200_000) {
            val phase = TouchPhase.entries.random(random)
            val event = set.touch(random.nextInt(14), phase, random.nextFloat(), random.nextFloat()) ?: return@repeat
            val pointers = event.fingers.map { it.pointer }
            check(pointers.size in 1..10 && pointers.toSet().size == pointers.size && pointers.all { it in 0..9 })
            val index = event.action shr MotionEvent.ACTION_POINTER_INDEX_SHIFT
            down = when (event.action and MotionEvent.ACTION_MASK) {
                MotionEvent.ACTION_DOWN -> pointers.toSet().also { check(down.isEmpty() && it.size == 1 && event.firstDown) }
                MotionEvent.ACTION_POINTER_DOWN -> pointers.toSet().also { same(it - down, setOf(pointers[index])) }
                MotionEvent.ACTION_MOVE -> down.also { same(pointers.toSet(), it) }
                MotionEvent.ACTION_POINTER_UP -> (down - pointers[index]).also { same(pointers.toSet(), down) }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> emptySet<Int>().also { same(pointers.toSet(), down) }
                else -> error("action ${event.action}")
            }
        }
    }
}
