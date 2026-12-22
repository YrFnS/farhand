package com.yrfns.farhand.host

import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.graphics.Point
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.projection.MediaProjection
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.Display
import android.view.Surface
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.BackendException.Kind
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * Android's screen sharing. Since Android 14 a yes from the owner is good for
 * one share with one virtual display, so both are kept while anything uses
 * them and for a moment after, and a turned phone or a second look through
 * the same session never asks again.
 */
internal class Projection private constructor(private val context: Context) {
    /** One share, from the owner's yes until it is stopped by whoever. */
    class Share(val projection: MediaProjection) {
        @Volatile
        var ended: BackendException? = null
        var display: VirtualDisplay? = null

        /** Who gets the picture. There is one virtual display, so there is one. */
        @Volatile
        var viewer: ProjectionMirror? = null

        fun check() {
            ended?.let { throw it }
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private var share: Share? = null
    private var users = 0

    /** The service's answer to the question that is open now. */
    private var answer: CompletableFuture<MediaProjection>? = null

    /** On Android 13 one yes is good until the app is closed. */
    @Volatile
    var kept: Pair<Int, Intent>? = null
        private set

    /** One question at a time. */
    private val asking = Any()

    /** Blocks while the owner is asked. Give it back with [release]. */
    fun acquire(): Share = synchronized(asking) {
        synchronized(this) {
            main.removeCallbacks(linger)
            share?.takeIf { it.ended == null }?.let {
                users++
                return it
            }
        }
        val projection = ask()
        synchronized(this) {
            val new = Share(projection)
            share = new
            users = 1
            projection.registerCallback(Stopped(new), main)
            new
        }
    }

    @Synchronized
    fun release(used: Share) {
        // A share that ended has no users to count: the next one starts anew.
        if (used !== share) return
        users--
        if (users <= 0) main.postDelayed(linger, LINGER_MILLIS)
    }

    private fun ask(): MediaProjection {
        val waiting = CompletableFuture<MediaProjection>()
        synchronized(this) { answer = waiting }
        try {
            ConsentActivity.open(context)
            return waiting.get(PATIENCE_SECONDS, TimeUnit.SECONDS)
        } catch (_: TimeoutException) {
            // From here on `started` says no. It may have said yes just now.
            synchronized(this) { answer = null }
            val late = if (waiting.isCompletedExceptionally) null else waiting.getNow(null)
            return late ?: throw BackendException(Kind.NotAllowed, if (locked()) BEHIND_LOCK else NO_ANSWER)
        } catch (e: ExecutionException) {
            throw e.cause as? BackendException ?: cant(e.cause)
        } finally {
            synchronized(this) { answer = null }
            ConsentActivity.over(context)
        }
    }

    /** The owner said yes. The service that has to run while sharing is told what they said. */
    fun allowed(result: Int, data: Intent) {
        // An old question can be answered long after it was given up on.
        if (synchronized(this) { answer } == null) return
        // The copy is for the next share. Newer systems refuse one that was used.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) kept = result to Intent(data)
        try {
            context.startForegroundService(ProjectionService.intent(context, result, data))
        } catch (e: IllegalStateException) {
            refused(BackendException(Kind.Failed, "Android didn't let farhand start sharing: ${e.message}"))
        }
    }

    @Synchronized
    fun refused(why: BackendException) {
        answer?.completeExceptionally(why)
    }

    /** False when nobody waits for it any more. */
    @Synchronized
    fun started(projection: MediaProjection): Boolean = answer?.complete(projection) ?: false

    private fun locked() = context.getSystemService(KeyguardManager::class.java).isKeyguardLocked

    private val linger = Runnable {
        synchronized(this) {
            if (users <= 0) share?.let { end(it, BackendException(Kind.Lost, "The share is over.")) }
        }
    }

    @Synchronized
    private fun end(which: Share, why: BackendException) {
        if (which.ended != null) return
        which.ended = why
        which.display?.release()
        which.projection.stop()
        if (which === share) {
            share = null
            users = 0
            context.stopService(Intent(context, ProjectionService::class.java))
        }
    }

    /** Android or the owner stopped it. */
    private inner class Stopped(private val which: Share) : MediaProjection.Callback() {
        override fun onStop() {
            if (which.ended != null) return
            val why = if (locked()) {
                // Not "lost": asking again at once would wake the phone that was just locked.
                BackendException(Kind.NotAllowed, LOCKED)
            } else {
                kept = null
                BackendException(Kind.NotAllowed, STOPPED)
            }
            end(which, why)
        }
    }

    companion object {
        private const val PATIENCE_SECONDS = 60L
        private const val LINGER_MILLIS = 10_000L
        private const val NO_ANSWER = "Nobody answered on the phone. Look at it and allow screen sharing."
        private const val BEHIND_LOCK = "The phone is locked, and Android's question waits behind the lock. " +
            "Unlock it and connect again. After farhand's setup from a PC nobody is asked."
        private const val STOPPED = "Screen sharing was stopped on the phone, or another app there began to " +
            "share or record the screen. Android lets one do it at a time."
        private const val LOCKED = "Android stopped sharing the screen when the phone locked. " +
            "Unlock it and connect again. After farhand's setup from a PC this no longer happens."

        @Volatile
        private var instance: Projection? = null

        fun of(context: Context): Projection = instance ?: synchronized(this) {
            instance ?: Projection(context.applicationContext).also { instance = it }
        }
    }
}

private fun cant(cause: Throwable?) =
    BackendException(Kind.Failed, "Android can't share the screen now (${cause?.message}).")

/** The default screen's size now, as a finger sees it. */
internal class PhoneScreen(context: Context) {
    private val context = context.applicationContext
    private val display: Display =
        context.getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY)

    fun geometry(): Geometry {
        val size = Point()
        @Suppress("DEPRECATION") // WindowMetrics needs a window, and the backend has none.
        display.getRealSize(size)
        return Geometry(Size(size.x, size.y), context.resources.configuration.densityDpi)
    }
}

/** The screen through Android's own sharing. */
internal class ProjectionMirror(context: Context) : Mirror {
    private val projection = Projection.of(context)
    private val screen = PhoneScreen(context)
    private val share = projection.acquire()
    private var shown = false

    override fun geometry(): Geometry = screen.geometry()

    override fun show(surface: Surface, size: Size, dpi: Int) {
        share.check()
        share.viewer = this
        shown = true
        val display = share.display
        if (display != null) {
            display.resize(size.width, size.height, dpi)
            display.surface = surface
            return
        }
        share.display = try {
            share.projection.createVirtualDisplay(
                "farhand",
                size.width,
                size.height,
                dpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                surface,
                null,
                null,
            )
        } catch (e: RuntimeException) {
            // No encoder would change that, so none is tried.
            share.check()
            throw cant(e)
        }
    }

    override fun check() {
        share.check()
        if (shown && share.viewer !== this) {
            throw BackendException(Kind.Failed, "Another device looks at this phone now.")
        }
    }

    override fun close() {
        if (share.viewer === this) {
            share.viewer = null
            if (share.ended == null) share.display?.surface = null
        }
        projection.release(share)
    }
}
