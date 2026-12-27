package com.yrfns.farhand.files

import com.yrfns.farhand.core.Direction
import com.yrfns.farhand.core.TransferPhase
import com.yrfns.farhand.core.TransferStatus
import java.io.File

/** Our copy of a folder on its way to `device`. */
class Outgoing(val device: String, val copy: File)

/**
 * The list once the core that ran it is gone. [waiting] has the files it hadn't spoken of.
 *
 * Only that core could send one file of a folder again. So whatever is left of a folder becomes one
 * line, and sending that sends all of it. A file that had failed before says why, unless more of its
 * folder was still to go.
 */
fun afterStop(
    items: Map<Long, TransferBook.Item>,
    waiting: Map<Long, Outgoing>,
    reason: String,
): Map<Long, TransferBook.Item> {
    val left = LinkedHashMap<Long, TransferBook.Item>()
    val folders = LinkedHashMap<File, TransferStatus>()
    // The next core counts from one again, and never gives a number below that.
    var number = 0L
    fun keep(status: TransferStatus, item: TransferBook.Item?, source: File?) {
        left[--number] = TransferBook.Item(status.copy(id = number), item?.place, source, item?.moving ?: false)
    }
    fun keepWhole(folder: File, device: String, why: String?) {
        if (why == reason || folder !in folders) {
            folders[folder] = TransferStatus(0, device, Direction.Sending, folder.name, 0, 0, TransferPhase.Failed, why)
        }
    }
    for (item in items.values) {
        val status = item.status
        val folder = item.source?.let { folderOf(it, status.name) }
        when {
            folder != null && status.phase != TransferPhase.Done ->
                keepWhole(folder, status.device, if (status.phase == TransferPhase.Running) reason else status.detail)
            status.phase == TransferPhase.Running -> keep(status.copy(phase = TransferPhase.Failed, detail = reason), item, item.source)
            else -> keep(status, item, item.source)
        }
    }
    waiting.values.forEach { keepWhole(it.copy, it.device, reason) }
    for ((folder, status) in folders) keep(status, null, folder)
    return left
}

/** The folder that this copy was sent with. Null for a file sent by itself. */
private fun folderOf(source: File, name: String): File? {
    val depth = name.count { it == '/' }
    return if (depth == 0) null else generateSequence(source) { it.parentFile }.elementAtOrNull(depth)
}
