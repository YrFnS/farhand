package com.yrfns.farhand.files

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Direction
import com.yrfns.farhand.core.TransferPhase
import com.yrfns.farhand.core.TransferStatus
import com.yrfns.farhand.node.Channels
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.settings.AppPrefs
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** The transfers since the app started, and what has to happen to their files. */
class TransferBook(private val context: Context, private val holder: NodeHolder, private val prefs: AppPrefs) {
    /** `place` is where a received file can be opened, `source` our copy of one being sent. */
    class Item(val status: TransferStatus, val place: Uri?, val source: File?, val moving: Boolean = false) {
        val running get() = moving || status.phase == TransferPhase.Running
    }

    val outbox = Outbox(context)
    private val inbox = Inbox(context)
    private val main = Handler(Looper.getMainLooper())
    private val disk = Executors.newSingleThreadExecutor { Thread(it, "files") }
    private val items = LinkedHashMap<Long, Item>()
    private val watchers = LinkedHashSet<() -> Unit>()
    /** For each file of a folder that the core hasn't spoken of yet. */
    private val folders = HashMap<Long, Outgoing>()
    /** Received since the owner last looked at the list, for one notification about all. */
    private var unseen = 0

    /** The newest first. */
    val list: List<Pair<Long, Item>> get() = items.entries.map { it.key to it.value }.reversed()

    init {
        disk.execute(outbox::clear)
        finishMoves()
        holder.watch { event ->
            when (event) {
                is NodeEvent.Transfer -> update(event.status)
                NodeEvent.State -> if (holder.node == null) interrupted()
                else -> Unit
            }
        }
    }

    fun watch(watcher: () -> Unit) {
        watchers += watcher
    }

    fun unwatch(watcher: () -> Unit) {
        watchers -= watcher
    }

    /** Sends our own copies, which are deleted once they arrived. False when the core refused. */
    fun send(device: String, files: List<File>): Boolean {
        val ids = holder.ask { it.sendFiles(device, files.map(File::getPath)) } ?: return false
        val folder = files.singleOrNull()?.takeIf { it.isDirectory }
        if (folder != null) {
            // Which number is which file comes with the core's first word on each.
            ids.forEach { folders[it] = Outgoing(device, folder) }
            changed()
            return true
        }
        ids.zip(files).forEach { (id, file) ->
            // A name and a size until the core's first word on it.
            val status = TransferStatus(id, device, Direction.Sending, file.name, file.length(), 0, TransferPhase.Running, null)
            items[id] = Item(items[id]?.status ?: status, null, file)
        }
        changed()
        return true
    }

    fun cancel(id: Long) {
        holder.ask { it.cancelTransfer(id) }
    }

    /** The core carries on where a file that is sent again stopped. */
    fun again(id: Long) {
        val item = items[id] ?: return
        val file = item.source ?: return
        if ('/' in item.status.name) {
            // Only the core knows which folder this file belongs to.
            val new = holder.ask { it.sendAgain(id) } ?: return
            items[new] = Item(items[new]?.status ?: item.status.copy(id = new, phase = TransferPhase.Running, detail = null), null, file)
            items.remove(id)
        } else if (send(item.status.device, listOf(file))) items.remove(id)
        changed()
    }

    fun clearFinished() {
        val finished = items.filterValues { !it.running }
        items.keys.removeAll(finished.keys)
        disk.execute { finished.values.forEach { it.source?.let(::discard) } }
        changed()
    }

    fun seen() {
        unseen = 0
        context.getSystemService(NotificationManager::class.java).cancel(Channels.FILES_ID)
    }

    private fun update(status: TransferStatus) {
        val source = items[status.id]?.source ?: folders.remove(status.id)?.let { File(it.copy.parentFile, status.name) }?.takeIf(File::exists)
        val received = status.phase == TransferPhase.Done && status.direction == Direction.Receiving
        items[status.id] = Item(status, null, source, moving = received && status.detail != null)
        if (status.phase == TransferPhase.Done && source != null) disk.execute { discard(source) }
        if (received) status.detail?.let { move(status, it) }
        changed()
    }

    /** With the node gone, no last word comes for what was running. */
    private fun interrupted() {
        val left = afterStop(items, folders, context.getString(R.string.transfer_interrupted))
        folders.clear()
        items.clear()
        items.putAll(left)
        changed()
    }

    private fun move(status: TransferStatus, path: String) {
        // The node may have stopped since. The file is here all the same.
        val root = if (holder.node == null) null else holder.ask { it.settings.downloadDir }
        prefs.unmoved += path
        disk.execute {
            var problem: String? = null
            val place = try {
                inbox.move(root ?: NodeHolder.received(context).path, File(path))
            } catch (_: IOException) {
                problem = context.getString(R.string.move_failed)
                null
            }
            main.post {
                if (problem == null) prefs.unmoved -= path
                moved(status.copy(detail = problem), path, place)
            }
        }
    }

    private fun moved(status: TransferStatus, path: String, place: Uri?) {
        // It has another number if the node stopped meanwhile.
        val id = items.entries.firstOrNull { (_, item) -> item.moving && item.status.detail == path }?.key
        if (id != null) items[id] = Item(status.copy(id = id), place, null)
        changed()
        unseen++
        if (watchers.isEmpty()) announce(status, place) else unseen = 0
    }

    /** Files that were whole when the app was stopped, before they reached Downloads. */
    private fun finishMoves() {
        val paths = prefs.unmoved.ifEmpty { return }
        val root = NodeHolder.received(context).path
        disk.execute {
            for (path in paths) {
                try {
                    if (File(path).exists()) inbox.move(root, File(path))
                    main.post { prefs.unmoved -= path }
                } catch (_: IOException) {
                    // Still there for the next start.
                }
            }
        }
    }

    private fun announce(status: TransferStatus, place: Uri?) {
        val one = unseen == 1 && place != null
        val open = if (one) view(place!!, status.name) else Intent(context, TransfersActivity::class.java)
        val press = PendingIntent.getActivity(
            context, Channels.FILES_ID, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val title = if (unseen == 1) status.name else context.resources.getQuantityString(R.plurals.files_received, unseen, unseen)
        context.getSystemService(NotificationManager::class.java).notify(
            Channels.FILES_ID,
            Notification.Builder(context, Channels.FILES)
                .setSmallIcon(R.drawable.ic_notification)
                .setColor(context.getColor(R.color.accent))
                .setContentTitle(title)
                .setContentText(context.getString(R.string.in_downloads))
                .setContentIntent(press)
                .setAutoCancel(true)
                .build(),
        )
    }

    /** Shows a received file with whatever app the owner has for it. */
    fun view(place: Uri, name: String): Intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(place, inbox.type(name))
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)

    private fun discard(copy: File) {
        copy.deleteRecursively()
        // Each batch has a folder of its own, and so has each folder in one. This stops where
        // others are still in it.
        generateSequence(copy.parentFile) { it.parentFile }.takeWhile { outbox.owns(it) && it.delete() }.count()
    }

    private fun changed() {
        holder.transfers(items.values.count { it.running } + folders.size)
        watchers.toList().forEach { it() }
    }
}
