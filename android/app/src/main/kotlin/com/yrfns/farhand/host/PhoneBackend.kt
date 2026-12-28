package com.yrfns.farhand.host

import android.content.Context
import android.os.storage.StorageManager
import com.yrfns.farhand.node.Notices
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Clipboard
import com.yrfns.farhand.core.ClipboardContent
import com.yrfns.farhand.core.Darkness
import com.yrfns.farhand.core.HostBackend
import com.yrfns.farhand.core.InputSink
import com.yrfns.farhand.core.Place
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource
import com.yrfns.farhand.helper.HelperDark
import com.yrfns.farhand.helper.HelperLink
import java.util.concurrent.atomic.AtomicBoolean

/** How long a display takes after the phone is awake. */
private const val LIT_MILLIS = 500L

/**
 * This phone as a device to control. Make one when the app starts, give it to
 * `Node.start`, and keep it. What goes with it:
 *
 * - [status] and [listen]: what works now, for the app's screen.
 * - [HostNotice]: `show` when a session starts, `hide` when the last ended,
 *   and `onStop` set to `node::stopAll`.
 * - [HostSetup]: what the owner can still switch on, and how.
 * - [HostStart]: starting at boot.
 * - [appOpened]: for the clipboard.
 * - [report]: what to send to whoever mends farhand.
 */
class PhoneBackend(context: Context) : HostBackend {
    private val context: Context = context.applicationContext
    private val link = HelperLink.of(this.context)
    private val screen = PhoneScreen(this.context)
    private val clipboard = PhoneClipboard(this.context, link)

    init {
        HostReport.watchCrashes(this.context)
    }

    /** What works now. Cheap enough to ask for whenever a screen is shown. */
    val status: HostStatus
        get() {
            val helper = link.alive
            return HostStatus(
                screen = if (helper) Way.Helper else Way.App,
                asksFirst = !helper && !HostSetup.captureAllowed(context),
                sound = if (helper) Way.Helper else if (PhoneSound.allowed(context)) Way.App else Way.None,
                touch = when {
                    helper && !link.touchRefused -> Way.Helper
                    TouchService.running != null -> Way.App
                    else -> Way.None
                },
                clipboard = clipboard.reading,
                canShowNotice = HostNotice.canShow(context),
            )
        }

    /** Calls [listener] when the helper or the accessibility service comes or goes. */
    fun listen(listener: HostStatusListener) = HostChanges.listen { listener.changed(status) }

    /**
     * Call it from `Activity.onWindowFocusChanged(true)`. Without the helper
     * Android lets farhand see what was copied only while it is in front.
     */
    fun appOpened() = clipboard.appOpened()

    /** Hands on what is on the clipboard now, for a button. Only while farhand is in front. */
    fun readClipboard(done: (ClipboardContent?) -> Unit) = clipboard.now(done)

    /** Not on the main thread: Android takes a moment to describe its encoders. */
    fun report(): String = HostReport.text(context, status)

    /** Ends the helper until the setup script starts it again. */
    fun stopHelper() = link.quit()

    override fun screens(): List<Screen> {
        val size = screen.geometry().size
        return listOf(Screen(0, "Screen", size.width, size.height, primary = true))
    }

    override fun openVideo(request: VideoRequest): VideoSource {
        val use = begin()
        val (source, awake) = use.orEnd("the screen") {
            val video = PhoneVideo(context, request, link)
            // Opening it has woken the phone, in most cases. A dark screen gives no picture, and
            // the viewer would wait for one without a word.
            try {
                if (!Wake.isOn(context)) Wake.now(context)
            } catch (e: BackendException) {
                video.close()
                throw e
            }
            video to Wake.keepOn(context)
        }
        return object : VideoSource by source {
            override fun next(timeoutUs: Long) = noted("the screen") { source.next(timeoutUs) }
            override fun close() = awake.use { use.after(source) }
        }
    }

    override fun openInput(): InputSink {
        val use = begin()
        val source = use.orEnd("touch") { PhoneInput(context, link) }
        return object : InputSink by source {
            override fun close() = use.after(source)
        }
    }

    override fun openAudio(): AudioSource {
        val use = begin()
        val source = use.orEnd("the sound") { PhoneSound.open(context, link) }
        return object : AudioSource by source {
            override fun next(timeoutUs: Long) = noted("the sound") { source.next(timeoutUs) }
            override fun close() = use.after(source)
        }
    }

    override fun darken(): Darkness {
        val use = begin()
        val (dark, awake) = use.orEnd("the dark screen") {
            if (!Wake.isOn(context)) {
                Wake.now(context)
                // Android says so before it has lit the display, which would undo the dark.
                Thread.sleep(LIT_MILLIS)
            }
            val dark = HelperDark.open(link, TouchService::lock) ?: throw BackendException(
                BackendException.Kind.Unsupported,
                "A phone's screen gets dark only with farhand's helper, and it doesn't run there. Start it from a PC " +
                    "with scripts/android.sh helper.",
            )
            // Asleep it would be locked, and light up with the next touch of its button.
            dark to Wake.keepOn(context)
        }
        return object : Darkness by dark {
            override fun close() = awake.use { use.after(dark) }
        }
    }

    override fun clipboard(): Clipboard = clipboard

    override fun places(): List<Place> {
        // Without it Android shows an app only its own files, which looks like an empty phone.
        if (!AllFiles.allowed()) {
            throw BackendException(
                BackendException.Kind.NotAllowed,
                "This phone doesn't let farhand see its files yet. On the phone, open farhand, tap this device's " +
                    "settings and then \"Allow access to all files\".",
            )
        }
        if (!Notices.canShow(context)) {
            throw BackendException(
                BackendException.Kind.NotAllowed,
                "This phone can't tell its owner who looks through the files. On the phone, open farhand, tap " +
                    "\"Allow notifications\" and leave its \"Messages\" on.",
            )
        }
        val storage = context.getSystemService(StorageManager::class.java)
        return storage.storageVolumes.mapNotNull { volume ->
            volume.directory?.let { Place(volume.getDescription(context), it.path) }
        }
    }

    /** Nobody looks at or touches this phone without its owner being told. */
    private fun begin(): Use {
        if (!HostNotice.canShow(context)) {
            // Lost and not refused: the core tries again by itself, so the picture comes once it is allowed.
            throw BackendException(
                BackendException.Kind.Lost,
                "This phone can't be controlled yet. On the phone, open farhand and tap \"Allow notifications\". " +
                    "The picture then comes by itself.",
            )
        }
        if (HostNotice.onStop == null) {
            throw BackendException(BackendException.Kind.Failed, "farhand on the phone hasn't finished starting.")
        }
        link.find()
        HostNotice.begin(context)
        return Use()
    }

    /** One thing in use. It ends once, however often it is closed. */
    private class Use {
        private val over = AtomicBoolean()

        fun <T> orEnd(what: String, open: () -> T): T = try {
            noted(what, open)
        } catch (e: Exception) {
            end()
            throw e
        }

        fun after(source: AutoCloseable) = try {
            source.close()
        } finally {
            end()
        }

        private fun end() {
            if (!over.getAndSet(true)) HostNotice.end()
        }
    }
}

/** Remembers a failure for the report, and puts one that Android didn't explain into words. */
private inline fun <T> noted(what: String, work: () -> T): T = try {
    work()
} catch (e: BackendException) {
    HostReport.note(what, e)
    throw e
} catch (e: RuntimeException) {
    HostReport.note(what, e)
    throw BackendException(
        BackendException.Kind.Failed,
        "Something went wrong with $what on the phone (${HostReport.describe(e)}).",
    )
}
