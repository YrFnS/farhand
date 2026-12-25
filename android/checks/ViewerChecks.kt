package com.yrfns.farhand.checks.viewer

import android.media.AudioManager
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.EndReason
import com.yrfns.farhand.core.PointerLook
import com.yrfns.farhand.core.ScreenShape
import com.yrfns.farhand.viewer.Backoff
import com.yrfns.farhand.viewer.DrawnPointer
import com.yrfns.farhand.viewer.OwnScreen
import com.yrfns.farhand.viewer.Patience
import com.yrfns.farhand.viewer.SoundBacklog
import com.yrfns.farhand.viewer.Spot
import com.yrfns.farhand.viewer.TextSize
import com.yrfns.farhand.viewer.ViewTransform
import com.yrfns.farhand.viewer.codecOrder
import com.yrfns.farhand.viewer.fitBox
import com.yrfns.farhand.viewer.fitted
import com.yrfns.farhand.viewer.isQuiet
import com.yrfns.farhand.viewer.needsAll
import com.yrfns.farhand.viewer.opusDelay
import com.yrfns.farhand.viewer.opusHead
import com.yrfns.farhand.viewer.panelRate
import com.yrfns.farhand.viewer.parameterSets
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.min
import kotlin.random.Random

fun main() {
    viewChecks()
    pointerChecks()
    backoffChecks()
    videoChecks()
    startChecks()
    ownScreenChecks()
    soundChecks()
    focusChecks()
    finish()
}

private const val SLACK = 0.05f

/** A call ends the sound for its own time, and a notification doesn't end it at all. */
private fun focusChecks() {
    check("a call is quiet") { require(isQuiet(AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) == true) }
    check("after it the sound is back") { require(isQuiet(AudioManager.AUDIOFOCUS_GAIN) == false) }
    check("another player takes over") { require(isQuiet(AudioManager.AUDIOFOCUS_LOSS) == true) }
    check("a short sound changes nothing") { require(isQuiet(AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) == null) }
}

private fun ownScreenChecks() {
    val tall = ScreenShape(1080, 2290, 184, 60)
    /** A phone in someone's hand, connected to a PC that can. */
    fun connected(asked: MutableList<ScreenShape?>) = OwnScreen(2.75f) { asked += it }.apply {
        room(1080, 2290)
        newSession()
        allowed = true
        told(null)
    }
    check("own screen: asked for once somebody wants it, and again when the phone is turned") {
        val asked = mutableListOf<ScreenShape?>()
        val own = connected(asked)
        holds(own.available && asked.isEmpty(), "nobody wants it yet")
        own.turn(true)
        same(listOf<ScreenShape?>(tall), asked)
        own.told(3)
        own.room(1080, 2290)
        own.fps = 60
        same(1, asked.size, "nothing changed")
        own.room(2290, 1080)
        own.text = TextSize.Large
        same(ScreenShape(2290, 1080, 184, 60), asked[1])
        same(ScreenShape(2290, 1080, 234, 60), asked[2])
        own.turn(false)
        same(listOf(null), asked.drop(3))
    }
    check("own screen: one that is wanted comes with each session, and only from those that can") {
        val asked = mutableListOf<ScreenShape?>()
        val own = connected(asked)
        own.turn(true)
        own.told(3)
        own.newSession()
        holds(own.id == null && !own.available, "it went with the session")
        own.allowed = true
        same(1, asked.size, "the next one may be a PC that can't")
        own.told(null)
        same(listOf<ScreenShape?>(tall, tall), asked)
    }
    check("own screen: a no isn't asked about again and again, but the owner may try once more") {
        val asked = mutableListOf<ScreenShape?>()
        val own = connected(asked)
        own.turn(true)
        own.told(null)
        same(1, asked.size)
        own.turn(true)
        same(2, asked.size)
        own.told(3)
        own.turn(true)
        same(2, asked.size, "it is there")
    }
    check("own screen: whoever may only look has none") {
        val asked = mutableListOf<ScreenShape?>()
        val own = OwnScreen(2.75f) { asked += it }
        own.room(1080, 2290)
        own.turn(true)
        own.newSession()
        own.told(null)
        holds(!own.available && asked.isEmpty(), "it would move every window")
        own.allowed = true
        same(listOf<ScreenShape?>(tall), asked)
        own.allowed = false
        same(listOf(tall, null), asked)
    }
}

private fun pointerChecks() {
    check("pointer: drawn here once this phone has placed it, and gone while a program hides it") {
        val pointer = DrawnPointer()
        pointer.start(true)
        holds(!pointer.shows, "nobody knows yet where it is")
        pointer.placed()
        holds(pointer.shows && pointer.needsPlaces, "placed, so it shows")
        holds(!pointer.looks(PointerLook.Hidden) && !pointer.shows, "a game hides it")
        holds(!pointer.needsPlaces, "and wants distances")
        holds(!pointer.looks(PointerLook.Arrow), "nothing moved meanwhile, so it is where it was")
        holds(pointer.shows, "so it shows again")
    }
    check("pointer: after moves in a game it is placed anew, once") {
        val pointer = DrawnPointer()
        pointer.start(true)
        pointer.placed()
        pointer.looks(PointerLook.Hidden)
        pointer.movedBy()
        holds(pointer.looks(PointerLook.Arrow), "the PC may have it anywhere")
        pointer.placed()
        holds(!pointer.looks(PointerLook.Text), "both agree now")
    }
    check("pointer: fingers on a touch screen have none, and nor has a picture that shows it") {
        val pointer = DrawnPointer()
        pointer.start(true)
        pointer.placed()
        pointer.touched()
        holds(!pointer.shows, "a finger is no pointer")
        pointer.start(false)
        pointer.placed()
        holds(!pointer.shows && !pointer.needsPlaces, "it is in the picture")
        pointer.movedBy()
        holds(!pointer.looks(PointerLook.Arrow), "and stays the PC's own")
    }
}

private fun viewChecks() {
    val random = Random(5)
    check("view: at first the whole picture shows, as large as fits, in its own shape") {
        repeat(20_000) {
            val view = ViewTransform()
            val w = random.nextInt(200, 4000).toFloat()
            val h = random.nextInt(200, 4000).toFloat()
            val pw = random.nextInt(100, 8000)
            val ph = random.nextInt(100, 5000)
            if (random.nextBoolean()) { view.room(w, h); view.picture(pw, ph) } else { view.picture(pw, ph); view.room(w, h) }
            val what = "$pw x $ph in $w x $h"
            holds(view.left >= -SLACK && view.top >= -SLACK, "$what is cut at the left or top")
            holds(view.left + view.shownWidth <= w + SLACK && view.top + view.shownHeight <= h + SLACK, "$what is cut")
            holds(min(w - view.shownWidth, h - view.shownHeight) < SLACK, "$what could be larger")
            holds(abs(view.shownWidth / view.shownHeight / (pw.toFloat() / ph) - 1) < 0.001f, "$what lost its shape")
            near((w - view.shownWidth) / 2, view.left, SLACK, what)
            near((h - view.shownHeight) / 2, view.top, SLACK, what)
        }
    }
    check("view: moved and zoomed at random, no gap opens and the limits hold") {
        repeat(3_000) {
            val view = ViewTransform()
            var w = random.nextInt(300, 3000).toFloat()
            var h = random.nextInt(300, 3000).toFloat()
            var covered = 0f
            view.room(w, h)
            view.picture(random.nextInt(300, 6000), random.nextInt(300, 4000))
            repeat(40) {
                when (random.nextInt(6)) {
                    0, 1 -> view.zoomBy(random.nextFloat() * 2 + 0.2f, random.nextFloat() * w, random.nextFloat() * h)
                    2, 3 -> view.panBy(random.nextFloat() * 4000 - 2000, random.nextFloat() * 4000 - 2000)
                    4 -> { covered = if (random.nextBoolean()) h / 2 else 0f; view.room(w, h, covered) }
                    else -> { val old = w; w = h; h = old; covered = 0f; view.room(w, h) }
                }
                noGap(view.left, view.shownWidth, w)
                noGap(view.top, view.shownHeight, h - covered)
                holds(view.zoom in view.minZoom - 0.001f..view.maxZoom + 0.001f, "zoom ${view.zoom}")
                if (covered == 0f) holds(view.zoom >= 0.999f, "smaller than fits without a keyboard: ${view.zoom}")
            }
            view.reset()
            view.room(w, h)
            holds(view.shownWidth <= w + SLACK && view.shownHeight <= h + SLACK, "reset shows everything")
        }
    }
    check("view: a finger's place goes there and back") {
        val view = ViewTransform().apply { room(1000f, 2000f); picture(1920, 1080) }
        view.zoomBy(3f, 500f, 1000f)
        view.panBy(-200f, 50f)
        val spot = view.spot(700f, 900f)
        near(700f, view.left + spot.x * view.shownWidth, SLACK)
        near(900f, view.top + spot.y * view.shownHeight, SLACK)
    }
    check("view: what is under a pinch stays under it") {
        val view = ViewTransform().apply { room(2400f, 1080f); picture(2560, 1440) }
        val before = view.spot(1500f, 400f)
        view.zoomBy(2.5f, 1500f, 400f)
        val after = view.spot(1500f, 400f)
        near(before.x, after.x, 0.0005f)
        near(before.y, after.y, 0.0005f)
    }
    check("view: a place beside the picture is its nearest edge") {
        val view = ViewTransform().apply { room(1000f, 2000f); picture(1000, 1000) }
        same(Spot(0f, 0f), view.spot(-50f, 10f))
        same(Spot(1f, 1f), view.spot(1200f, 1990f))
        holds(!view.holds(500f, 400f, 50f) && view.holds(500f, 460f, 50f), "slack")
    }
    check("view: the keyboard moves the picture up and lets all of it show") {
        val view = ViewTransform().apply { room(1080f, 2400f); picture(1080, 2400) }
        view.room(1080f, 2400f, covered = 1000f)
        view.follow(Spot(0.5f, 0.95f), margin = 100f)
        val place = view.top + 0.95f * view.shownHeight
        holds(place <= 1301f, "typed text at $place is covered")
        view.zoomBy(0.01f, 540f, 700f)
        holds(view.shownHeight <= 1400f + SLACK && view.top >= -SLACK, "all of it above the keyboard")
        view.room(1080f, 2400f)
        near(1f, view.zoom, 0.001f, "full size again;")
    }
    check("view: a zoomed view follows the pointer into every corner") {
        val view = ViewTransform().apply { room(1000f, 600f); picture(1920, 1080); zoomBy(4f, 0f, 0f) }
        for (spot in listOf(Spot(0f, 0f), Spot(1f, 0f), Spot(1f, 1f), Spot(0f, 1f), Spot(0.4f, 0.6f))) {
            view.follow(spot, 80f)
            val x = view.left + spot.x * view.shownWidth
            val y = view.top + spot.y * view.shownHeight
            holds(x in -SLACK..1000f + SLACK && y in -SLACK..600f + SLACK, "$spot is at $x, $y")
        }
    }
    check("view: nothing breaks before sizes are known") {
        val view = ViewTransform()
        view.zoomBy(2f, 1f, 1f); view.panBy(1f, 1f); view.follow(Spot(1f, 1f), 1f); view.reset()
        same(Spot(0f, 0f), view.spot(5f, 5f))
        holds(!view.holds(0f, 0f, 10f), "no picture yet")
    }
}

private fun noGap(start: Float, size: Float, room: Float) {
    if (size <= room + SLACK) near((room - size) / 2, start, 1f, "centred;")
    else holds(start <= SLACK && start + size >= room - SLACK, "gap: $start, $size in $room")
}

private fun backoffChecks() {
    check("backoff: waits longer each time, up to a limit, for ever") {
        val backoff = Backoff()
        same(listOf(500L, 1_000L, 2_000L, 4_000L, 8_000L, 15_000L, 15_000L), List(7) { backoff.next() })
        repeat(200) { same(15_000L, backoff.next()) }
    }
    check("backoff: only a session that held starts it over") {
        val backoff = Backoff()
        repeat(4) { backoff.next() }
        backoff.held(3_000)
        same(8_000L, backoff.next())
        backoff.held(60_000)
        same(500L, backoff.next())
    }
    check("backoff: a decision of the other side is not tried again") {
        same(listOf(EndReason.Failed), EndReason.entries.filter { Backoff.retries(it) })
    }
}

private fun videoChecks() {
    val hevc = listOf(Codec.Hevc, Codec.H264)
    check("codecs: hardware first, in the owner's order") {
        same(hevc, codecOrder(hevc, hevc.toSet(), emptySet()))
        same(listOf(Codec.H264, Codec.Hevc), codecOrder(hevc, setOf(Codec.H264), setOf(Codec.Hevc)))
        same(listOf(Codec.H264), codecOrder(hevc, setOf(Codec.H264), emptySet()))
        same(listOf(Codec.H264), codecOrder(listOf(Codec.H264), hevc.toSet(), emptySet()))
        same(listOf(Codec.H264), codecOrder(hevc, emptySet(), emptySet()))
    }
    check("size: a picture is asked for in the shape of its screen and never made larger") {
        same(2400 to 1080, fitBox(2400, 1080, 3840, 2160))
        same(1080 to 2400, fitBox(2400, 1080, 1440, 3120))
        same(1920 to 1080, fitted(3840, 2160, 2400, 1080))
        same(1280 to 720, fitted(1280, 720, 2400, 1080))
        same(3840 to 2160, fitted(3840, 2160, 0, 0))
        // Of a 2560 wide screen this phone gets 1920. Held upright it shows 1080 of them.
        same(false, needsAll(false, 1080f, 1920, 2560))
        same(false, needsAll(false, 1920f, 1920, 2560))
        same(true, needsAll(false, 2400f, 1920, 2560))
        same(true, needsAll(true, 2000f, 1920, 2560))
        same(false, needsAll(false, 2000f, 1920, 2560))
        same(false, needsAll(true, 1920f, 1920, 2560))
        same(false, needsAll(false, 9000f, 1280, 1280))
    }
    check("panel: the fastest rate that shows each picture equally long") {
        same(120f, panelRate(60, listOf(60f, 90f, 120f)))
        same(120f, panelRate(30, listOf(60f, 90f, 120f)))
        same(90f, panelRate(90, listOf(60f, 90f, 120f)))
        same(120.00001f, panelRate(60, listOf(60.000004f, 120.00001f)))
        same(60f, panelRate(60, listOf(60f)))
        same(144f, panelRate(144, listOf(60f, 120f)))
        same(59.94f, panelRate(60, listOf(59.94f)))
    }
}

private fun startChecks() {
    fun unit(vararg bytes: Int, long: Boolean = true) =
        (if (long) byteArrayOf(0) else byteArrayOf()) + byteArrayOf(0, 0, 1) + ByteArray(bytes.size) { bytes[it].toByte() }
    fun sets(codec: Codec, vararg units: ByteArray): List<List<Int>>? {
        // Not at the start of its buffer, like what the core hands over may be.
        val all = units.fold(ByteArray(5)) { a, b -> a + b }
        val data = ByteBuffer.allocateDirect(all.size + 3).put(all).flip().position(5) as ByteBuffer
        val found = parameterSets(codec, data)
        same(5, data.position(), "the picture is still whole;")
        return found?.map { set -> List(set.remaining()) { set.get(it).toInt() and 0xFF } }
    }
    val one = listOf(0, 0, 0, 1)
    check("start: H.264 has its two sets apart, without what is around them") {
        same(
            listOf(one + listOf(0x67, 100, 0, 3, 7), one + listOf(0x68, 9)),
            sets(
                Codec.H264, unit(0x09, 0x10), unit(0x67, 100, 0, 3, 7), unit(0x68, 9, long = false),
                unit(0x06, 5, 1, 0x80), unit(0x65, 1, 2, 3),
            ),
        )
    }
    check("start: HEVC has all three in one, in their order") {
        same(
            listOf(one + listOf(0x40, 1, 5) + one + listOf(0x42, 1, 6) + one + listOf(0x44, 1, 7)),
            sets(Codec.Hevc, unit(0x44, 1, 7), unit(0x40, 1, 5), unit(0x42, 1, 6), unit(0x26, 1, 0, 0)),
        )
    }
    check("video: a busy decoder gets its time, and no more") {
        fun tries(free: Int, limit: Long): Pair<Boolean, Int> {
            var now = Long.MAX_VALUE - 3 // Java's clock may start anywhere.
            var count = 0
            val settled = Patience(limit, { now }, { now += 2 }).until { ++count == free }
            return settled to count
        }
        same(true to 1, tries(free = 1, limit = 0), "with room at once;")
        same(true to 30, tries(free = 30, limit = 200), "with room after 58;")
        same(false to 101, tries(free = 500, limit = 200), "with none for long;")
    }
    check("start: a key frame that lacks one gives none") {
        same(null, sets(Codec.H264, unit(0x67, 1), unit(0x65, 1)))
        same(null, sets(Codec.H264, unit(0x65, 1), unit(0x67, 1), unit(0x68, 1)))
        same(null, sets(Codec.Hevc, unit(0x42, 1, 6), unit(0x44, 1, 7), unit(0x26, 1)))
        same(null, sets(Codec.H264))
        same(null, sets(Codec.H264, byteArrayOf(0, 0, 1)))
    }
}

private fun soundChecks() {
    check("opus: the header is what RFC 7845 says") {
        val head = opusHead(48_000, 2)
        val bytes = ByteArray(head.remaining()).also { head.get(it) }
        same(
            "4f707573486561640102000080bb0000000000",
            bytes.joinToString("") { "%02x".format(it) },
        )
        same(8, opusDelay(80_000_000).remaining())
    }
    check("sound: skips when 100 ms behind and goes on once it caught up") {
        val backlog = SoundBacklog(48_000)
        fun packet(head: Int) = backlog.take(head).also { if (it) backlog.wrote(960) }
        val taken = (1..20).count { packet(0) }
        same(6, taken, "packets of 20 ms while nothing plays;")
        holds(!packet(2_880), "60 ms are still waiting")
        holds(packet(3_840), "40 ms are waiting, so it goes on")
    }
    check("sound: Android's counter may run over") {
        val backlog = SoundBacklog(48_000)
        var head = -4_800
        backlog.take(head)
        repeat(1_000) {
            holds(backlog.take(head), "skipped at $head, ${backlog.waiting} waiting")
            backlog.wrote(960)
            head += 960
        }
    }
}
