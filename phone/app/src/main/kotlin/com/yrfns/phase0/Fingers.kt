package com.yrfns.phase0

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.graphics.Path
import android.os.Handler
import java.io.Closeable
import java.net.InetAddress
import java.net.Socket
import java.nio.ByteBuffer

/** One way to touch the screen from a program. Each follows a remote finger that moves live. */
interface Finger : Closeable {
    /** Follows [position] until it answers null, then lifts and calls [done] with null or an error. */
    fun follow(position: () -> Pair<Float, Float>?, done: (String?) -> Unit)
}

/**
 * Through the accessibility service. Android takes whole strokes only, so a live finger is a chain
 * of short strokes, each sent once the one before has ended.
 */
class GestureFinger(private val service: AccessibilityService, private val handler: Handler) : Finger {

    override fun follow(position: () -> Pair<Float, Float>?, done: (String?) -> Unit) {
        val start = position() ?: return done("nothing to follow")
        step(null, start, position, done)
    }

    private fun step(
        before: StrokeDescription?,
        from: Pair<Float, Float>,
        position: () -> Pair<Float, Float>?,
        done: (String?) -> Unit,
    ) {
        val target = position()
        val to = target ?: from
        val path = Path().apply {
            moveTo(from.first, from.second)
            lineTo(to.first, to.second)
        }
        val more = target != null
        val stroke = before?.continueStroke(path, 0, STROKE_MILLIS, more) ?: StrokeDescription(path, 0, STROKE_MILLIS, more)
        val sent = service.dispatchGesture(
            GestureDescription.Builder().addStroke(stroke).build(),
            object : AccessibilityService.GestureResultCallback() {
                override fun onCompleted(gesture: GestureDescription?) = if (more) step(stroke, to, position, done) else done(null)

                override fun onCancelled(gesture: GestureDescription?) = done("Android cancelled the gesture")
            },
            handler,
        )
        if (!sent) done("Android refused the gesture")
    }

    override fun close() = Unit

    private companion object {
        /** One frame at 60 Hz. */
        const val STROKE_MILLIS = 16L
    }
}

/** Through [Helper], which must be running with ADB's rights. */
class HelperFinger(token: String, private val handler: Handler) : Finger {
    private val socket = Socket(InetAddress.getLoopbackAddress(), Helper.PORT).apply {
        tcpNoDelay = true
        getOutputStream().write(token.toByteArray())
    }

    override fun follow(position: () -> Pair<Float, Float>?, done: (String?) -> Unit) {
        Thread {
            val error = try {
                var at = position()
                var action = Helper.DOWN
                while (at != null) {
                    send(action, at)
                    action = Helper.MOVE
                    Thread.sleep(MOVE_MILLIS)
                    val next = position()
                    if (next == null) send(Helper.UP, at)
                    at = next
                }
                null
            } catch (e: java.io.IOException) {
                "the helper stopped: ${e.message}"
            }
            handler.post { done(error) }
        }.start()
    }

    private fun send(action: Int, at: Pair<Float, Float>) {
        socket.getOutputStream().write(ByteBuffer.allocate(12).putInt(action).putFloat(at.first).putFloat(at.second).array())
    }

    override fun close() = socket.close()

    private companion object {
        /** 125 touches a second, as a good touch screen gives. */
        const val MOVE_MILLIS = 8L
    }
}
