package com.yrfns.phase0

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.MotionEvent
import android.widget.TextView
import java.io.IOException
import kotlin.concurrent.thread

/**
 * Drags a remote-style finger across the screen, once through accessibility and once through the
 * helper, and measures how far behind the touches arrive.
 */
class TouchTestActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var view: TextView
    private var run: Run? = null

    /** One drag at a constant speed, so every position says when it was asked for. */
    private class Run(val startX: Float, val endX: Float, val y: Float) {
        @Volatile var startedAt = 0L
        val behind = mutableListOf<Double>()
        val gaps = mutableListOf<Double>()
        var lastAt = 0L
        var cancelled = false

        fun position(): Pair<Float, Float>? {
            val now = SystemClock.elapsedRealtimeNanos()
            if (startedAt == 0L) startedAt = now
            val part = (now - startedAt) / DRAG_NANOS
            return if (part > 1) null else startX + (endX - startX) * part.toFloat() to y
        }

        fun received(x: Float) {
            val now = SystemClock.elapsedRealtimeNanos()
            if (lastAt != 0L) gaps += (now - lastAt) / 1e6
            lastAt = now
            val askedAt = startedAt + ((x - startX) / (endX - startX)).toDouble() * DRAG_NANOS
            behind += (now - askedAt) / 1e6
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        view = TextView(this).apply {
            text = getString(R.string.dont_touch)
            gravity = Gravity.CENTER
            textSize = 20f
            setTextColor(Color.BLACK)
            setBackgroundColor(Color.WHITE)
        }
        setContentView(view)
        handler.postDelayed({ gesture() }, SETTLE_MILLIS)
    }

    private fun gesture() {
        val service = TouchService.running
        if (service == null) {
            Results.add(this, "Touch by accessibility: skipped, the service is off")
            helper()
        } else {
            measure("Touch by accessibility", GestureFinger(service, handler), ::helper)
        }
    }

    private fun helper() {
        val token = Memory(this).helperToken
        // Opening a connection isn't allowed on the main thread.
        thread {
            val finger = try {
                if (token.length == Helper.TOKEN_LENGTH) HelperFinger(token, handler) else null
            } catch (_: IOException) {
                null
            }
            handler.post {
                if (finger == null) {
                    Results.add(this, "Touch by helper: skipped, the helper isn't running")
                    finish()
                } else {
                    measure("Touch by helper", finger, ::finish)
                }
            }
        }
    }

    private fun measure(name: String, finger: Finger, then: () -> Unit) = drag(name, finger, emptyList(), then)

    private fun drag(name: String, finger: Finger, before: List<Run>, then: () -> Unit) {
        if (isDestroyed) return finger.close()
        val run = Run(view.width * 0.15f, view.width * 0.85f, view.height * 0.5f)
        this.run = run
        finger.follow(run::position) { error ->
            // The last touches are still on their way.
            handler.postDelayed({
                val runs = before + run
                if (error == null && runs.size < DRAGS) {
                    drag(name, finger, runs, then)
                } else {
                    finger.close()
                    report(name, runs, error)
                    then()
                }
            }, REST_MILLIS)
        }
    }

    private fun report(name: String, runs: List<Run>, error: String?) {
        val behind = runs.flatMap { it.behind }
        val gaps = runs.flatMap { it.gaps }
        val cancelled = runs.count { it.cancelled }
        Results.add(
            this,
            "$name: behind the finger ${behind.spread()}; between touches ${gaps.spread()}; " +
                "$cancelled of ${runs.size} drags cancelled" + (error?.let { "; stopped early: $it" } ?: ""),
        )
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE -> run?.received(event.rawX)
            MotionEvent.ACTION_CANCEL -> run?.cancelled = true
        }
        return true
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    private companion object {
        const val DRAG_NANOS = 1.5e9
        const val DRAGS = 6
        const val SETTLE_MILLIS = 1_000L
        const val REST_MILLIS = 400L
    }
}
