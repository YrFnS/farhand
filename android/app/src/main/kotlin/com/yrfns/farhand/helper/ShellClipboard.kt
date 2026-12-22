package com.yrfns.farhand.helper

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.host.Clips
import com.yrfns.farhand.host.HostReport
import java.io.IOException
import java.util.concurrent.CopyOnWriteArraySet

/** The clipboard, which ADB's rights open in the background too. */
internal class ShellClipboard {
    /** Some phones have none, or keep ADB away from it. The rest of the helper works all the same. */
    private val manager = try {
        ShellContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    } catch (e: RuntimeException) {
        HostReport.note("the helper's clipboard", e)
        null
    }
    private val main = Handler(Looper.getMainLooper())
    private val watchers = CopyOnWriteArraySet<Wire>()

    /** What was on the clipboard before farhand typed through it. */
    private var before: ClipData? = null
    private var typing = false

    init {
        guarded { manager?.addPrimaryClipChangedListener { guarded(::changed) } }
    }

    /** An exception on the main thread would end the helper, with all that others are doing in it. */
    private fun guarded(work: () -> Unit) {
        try {
            work()
        } catch (e: RuntimeException) {
            HostReport.note("the helper's clipboard", e)
        }
    }

    /** Until the app hangs up. It says nothing on this channel but Quit. */
    fun serve(wire: Wire, quit: () -> Unit) {
        watchers.add(wire)
        try {
            wire.receive().expect(Kind.Quit)
            quit()
        } finally {
            watchers.remove(wire)
        }
    }

    private fun changed() {
        // Typed text and what is put back after it are nobody's copies.
        if (synchronized(this) { typing } || watchers.isEmpty()) return
        val clip = manager?.primaryClip ?: return
        if (clip.itemCount == 0 || Clips.isSecret(clip.description)) return
        val item = clip.getItemAt(0)
        val text = item.text?.toString()
        val html = item.htmlText
        val picture = clip.description.hasMimeType("image/*")
        for (wire in watchers) {
            // Writing would hold up this thread, which all of Android's calls come on.
            Thread({
                try {
                    if (picture) wire.send(Kind.ClipPicture)
                    else if (text != null || html != null) wire.send(Kind.Clip) { writeText(text); writeText(html) }
                } catch (_: IOException) {
                    // Too long, or the app has just gone.
                }
            }, "farhand-copy").start()
        }
    }

    /** Puts [text] on the clipboard for as long as [press] needs it, marked as a secret. */
    fun paste(text: String, press: () -> Unit) {
        if (manager == null) {
            throw BackendException(BackendException.Kind.Unsupported, "The helper can't use this phone's clipboard.")
        }
        synchronized(this) {
            if (!typing) before = manager.primaryClip
            typing = true
        }
        val clip = ClipData.newPlainText("farhand", text)
        clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        manager.setPrimaryClip(clip)
        press()
        main.removeCallbacks(putBack)
        main.postDelayed(putBack, PASTE_MILLIS)
        // Another piece of the same text must not replace this one before it was read.
        Thread.sleep(BETWEEN_MILLIS)
    }

    private val putBack = Runnable {
        val old = synchronized(this) { before.also { before = null } }
        try {
            if (old != null) manager?.setPrimaryClip(old) else manager?.clearPrimaryClip()
        } catch (_: RuntimeException) {
            // A picture belongs to the app that copied it, and only it can lend it out.
            guarded { manager?.clearPrimaryClip() }
        }
        // The change is announced a moment later, and is not to be told.
        main.postDelayed({ synchronized(this) { if (before == null) typing = false } }, SETTLE_MILLIS)
    }

    private companion object {
        const val PASTE_MILLIS = 600L
        const val BETWEEN_MILLIS = 100L
        const val SETTLE_MILLIS = 200L
    }
}
