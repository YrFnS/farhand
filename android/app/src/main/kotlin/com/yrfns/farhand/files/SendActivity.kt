package com.yrfns.farhand.files

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.OperationCanceledException
import android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
import android.widget.ProgressBar
import android.widget.TextView
import com.yrfns.farhand.R
import com.yrfns.farhand.home.platformName
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.tell
import com.yrfns.farhand.ui.wide
import java.io.IOException
import kotlin.concurrent.thread

/**
 * Sends files: what another app shared, or what the owner picks. It stays until all are copied,
 * because the permission to read them goes when it does.
 */
class SendActivity : FarhandActivity() {
    private var files: List<Uri> = emptyList()
    private var text: String? = null
    private var folder: Uri? = null
    private var copying: CancellationSignal? = null
    private var picked = false

    /**
     * Only our own screens may name the device. Other apps come in through the share sheet's alias
     * of this activity, and there the owner always chooses.
     */
    private val device
        get() = intent.takeIf { componentName.className == SendActivity::class.java.name }?.getStringExtra(DEVICE)

    private val wantsFolder get() = intent.getBooleanExtra(FOLDER, false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android ended the app under the file picker. What was picked still comes.
        picked = savedInstanceState != null
        if (device != null) picking++
    }

    override fun onOpen() {
        files = shared()
        text = if (files.isEmpty() && intent.action == Intent.ACTION_SEND) intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString() else null
        if (device != null) pick() else choose()
    }

    override fun onNode(event: NodeEvent) {
        if ((event == NodeEvent.Devices || event == NodeEvent.State) && device == null && copying == null) choose()
    }

    override fun onDestroy() {
        copying?.cancel()
        if (device != null) picking--
        super.onDestroy()
    }

    private fun shared(): List<Uri> = when (intent.action) {
        Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java))
        Intent.ACTION_SEND_MULTIPLE ->
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java).orEmpty().filterNotNull()
        else -> emptyList()
    }

    private fun choose() {
        root.removeAllViews()
        page(getString(R.string.send_to)).apply {
            if (files.isEmpty() && text == null) {
                card { row(getString(R.string.nothing_shared)) }
                return
            }
            addView(label(what(), 14f, R.color.ink_soft), wide(start = 4))
            card {
                if (holder.devices.isEmpty()) {
                    val starting = holder.state == NodeHolder.State.Starting
                    row(getString(if (starting) R.string.node_starting else R.string.no_devices))
                }
                holder.devices.forEach { row(it.name, platformName(it.platform)) { send(it.id) } }
            }
        }
    }

    private fun what() = when {
        text != null -> getString(R.string.shared_text)
        folder != null -> getString(R.string.reading_folder)
        else -> resources.getQuantityString(R.plurals.files_to_send, files.size, files.size)
    }

    private fun pick() {
        if (picked) return
        picked = true
        val intent = if (wantsFolder) Intent(Intent.ACTION_OPEN_DOCUMENT_TREE) else Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        try {
            startActivityForResult(intent, PICK)
        } catch (_: ActivityNotFoundException) {
            notice(getString(R.string.no_such_screen))
            finish()
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        val to = device
        if (requestCode != PICK || to == null) return
        if (wantsFolder) folder = data?.data
        val clip = data?.clipData
        files = if (clip != null) (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri } else listOfNotNull(data?.data)
        if (resultCode != Activity.RESULT_OK || files.isEmpty()) finish() else send(to)
    }

    private fun send(to: String) {
        if (copying != null) return
        val cancel = CancellationSignal().also { copying = it }
        window.addFlags(FLAG_KEEP_SCREEN_ON)
        root.removeAllViews()
        lateinit var line: TextView
        val bar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { max = 1_000 }
        page(getString(R.string.preparing)).card {
            line = label(what())
            addView(line, wide(top = 8))
            addView(bar, wide(top = 12))
            addView(button(getString(R.string.cancel), press = ::finish), wide(top = 12))
        }
        val sources = files
        val note = text
        val tree = folder
        thread(name = "copying") {
            try {
                val show = { now: Outbox.Progress ->
                    runOnUiThread {
                        line.text = if (now.count > 1) getString(R.string.copying_of, now.name, now.index + 1, now.count) else now.name
                        bar.isIndeterminate = now.size == null
                        now.size?.takeIf { it > 0 }?.let { bar.progress = (now.done * 1_000 / it).toInt() }
                    }
                }
                val outbox = app.transfers.outbox
                val copies = if (tree != null) listOf(outbox.copyFolder(tree, cancel, show)) else outbox.copy(sources, note, cancel, show)
                runOnUiThread { copied(to, copies) }
            } catch (_: OperationCanceledException) {
                // The owner left, and the copies are gone.
            } catch (e: IOException) {
                runOnUiThread { failed(e.message ?: getString(R.string.copy_failed, "")) }
            }
        }
    }

    private fun copied(to: String, copies: List<java.io.File>) {
        if (isDestroyed) return copies.forEach { it.deleteRecursively() }
        if (app.transfers.send(to, copies)) {
            startActivity(Intent(this, TransfersActivity::class.java))
            finish()
        } else {
            copies.forEach { it.deleteRecursively() }
            failed(getString(R.string.send_refused))
        }
    }

    private fun failed(reason: String) {
        if (isDestroyed) return
        copying = null
        window.clearFlags(FLAG_KEEP_SCREEN_ON)
        root.removeAllViews()
        page(getString(R.string.send_files)).card { row(reason) }
        tell(getString(R.string.send_files), reason)
    }

    companion object {
        private const val PICK = 1
        private const val DEVICE = "device"
        private const val FOLDER = "folder"
        private var picking = 0

        /** One of these that the owner's own screens or another device opened is there now. */
        val isPicking get() = picking > 0

        /** Lets the owner pick files for a device. */
        fun intent(context: Context, device: String): Intent =
            Intent(context, SendActivity::class.java).putExtra(DEVICE, device)

        /** The same for one folder with all that is in it. */
        fun folderIntent(context: Context, device: String): Intent = intent(context, device).putExtra(FOLDER, true)
    }
}
