package com.yrfns.farhand.host

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Clipboard
import com.yrfns.farhand.core.ClipboardContent
import com.yrfns.farhand.core.OnClipboard
import com.yrfns.farhand.helper.HelperLink

/**
 * This phone's clipboard. Any app may write it. Reading comes from whoever is
 * allowed to: the helper, farhand itself while it is open, or [CopyButton].
 */
internal class PhoneClipboard(private val context: Context, private val link: HelperLink) : Clipboard {
    private val manager = context.getSystemService(ClipboardManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val worker = Handler(HandlerThread("farhand-clip").apply { start() }.looper)

    @Volatile
    private var tell: OnClipboard? = null
    private var last: ClipboardContent? = null
    private var since = Long.MAX_VALUE

    val reading: ClipboardReading
        get() = when {
            link.alive -> ClipboardReading.Always
            TouchService.running != null -> ClipboardReading.AfterCopyButton
            else -> ClipboardReading.WhileOpen
        }

    override fun watch(onChange: OnClipboard) {
        val first = tell == null
        tell = onChange
        if (!first) return
        since = System.currentTimeMillis()
        // Android calls this only while it lets farhand read, so with farhand open.
        manager.addPrimaryClipChangedListener { work { manager.primaryClip?.let { read(context, it) } } }
        CopyButton.watching = { !link.alive }
        CopyButton.onCopy = { from, clip -> work { read(from, clip) } }
        link.onClip = { text, html -> work { changed(ClipboardContent(text, html, null)) } }
        // The helper can tell that a picture was copied, but not open it.
        link.onClipPicture = { TouchService.running?.lookAtClipboard() }
    }

    /** farhand is on the screen, so it may look at what was copied before that. */
    fun appOpened() {
        work {
            val clip = manager.primaryClip
            if (clip != null && clip.description.timestamp > since) read(context, clip)
        }
    }

    /**
     * Hands on what is there, even if it went before. [done] hears on the main thread whether there
     * was anything to send. A large picture takes a while to read.
     */
    fun sendNow(done: (Boolean) -> Unit) {
        work {
            var sent = false
            try {
                manager.primaryClip?.let { Clips.read(context, it) }?.let {
                    last = it
                    tell?.changed(it)
                    sent = true
                }
            } finally {
                main.post { done(sent) }
            }
        }
    }

    /** An exception on the worker's thread would end the whole app over one odd copy. */
    private fun work(job: () -> Unit) {
        worker.post {
            try {
                job()
            } catch (e: RuntimeException) {
                HostReport.note("the clipboard", e)
            }
        }
    }

    private fun read(from: Context, clip: ClipData) {
        Clips.read(from, clip)?.let(::changed)
    }

    /** The same copy can be noticed in more than one way. */
    private fun changed(content: ClipboardContent) {
        val before = last
        last = content
        val same = before != null && before.text == content.text && before.html == content.html &&
            before.png.contentEquals(content.png)
        if (!same) tell?.changed(content)
    }

    override fun set(content: ClipboardContent) {
        try {
            val clip = Clips.write(context, content) ?: return
            work { last = content }
            manager.setPrimaryClip(clip)
        } catch (e: RuntimeException) {
            // Android passes a clip in one piece, and refuses one that is too long.
            throw BackendException(
                BackendException.Kind.Failed,
                "The phone didn't take this for its clipboard. It may be too long (${e.javaClass.simpleName}).",
            )
        }
    }
}
