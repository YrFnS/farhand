package com.yrfns.farhand.files

import android.content.ActivityNotFoundException
import android.text.format.Formatter
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Direction
import com.yrfns.farhand.core.TransferPhase
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.wide

/** Files on their way and those that arrived. */
class TransfersActivity : FarhandActivity() {
    private class Line(val id: Long, val detail: TextView, val bar: ProgressBar)

    private lateinit var body: LinearLayout
    private var lines = emptyList<Line>()
    private var shape: List<Any?> = emptyList()
    private val watcher: () -> Unit = ::refresh

    override fun onOpen() {
        body = page(getString(R.string.transfers))
    }

    override fun onShow() {
        app.transfers.watch(watcher)
        app.transfers.seen()
        refresh()
    }

    override fun onHide() = app.transfers.unwatch(watcher)

    /** Progress comes a few times a second, so only a changed list is built anew. */
    private fun refresh() {
        val list = app.transfers.list
        val now = list.map { (id, item) -> listOf(id, item.status.phase, item.place, item.moving) }
        if (now != shape || lines.isEmpty()) {
            shape = now
            build(list)
        }
        val items = list.toMap()
        lines.forEach { line -> items[line.id]?.let { show(line, it) } }
    }

    private fun build(list: List<Pair<Long, TransferBook.Item>>) {
        body.removeAllViews()
        if (list.isEmpty()) {
            lines = emptyList()
            body.card { row(getString(R.string.no_transfers), getString(R.string.no_transfers_help)) }
            return
        }
        lines = list.map { (id, item) -> body.add(id, item) }
        if (list.any { !it.second.running }) {
            body.addView(button(getString(R.string.clear_list), press = app.transfers::clearFinished), body.wide(top = 16))
        }
    }

    private fun ViewGroup.add(id: Long, item: TransferBook.Item): Line {
        val detail = label("", 14f, R.color.ink_soft)
        val bar = ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal).apply { max = 1_000 }
        card {
            addView(label(item.status.name), wide(top = 4))
            addView(detail, wide())
            if (item.running) addView(bar, wide(top = 8))
            action(id, item)?.let { addView(it, wide(top = 8)) }
        }
        return Line(id, detail, bar)
    }

    private fun action(id: Long, item: TransferBook.Item): Button? {
        val place = item.place
        return when {
            item.moving -> null
            item.running -> button(getString(R.string.cancel)) { app.transfers.cancel(id) }
            place != null -> button(getString(R.string.open)) { open(place, item.status.name) }
            item.status.phase == TransferPhase.Failed && item.source != null ->
                button(getString(R.string.try_again)) { app.transfers.again(id) }
            else -> null
        }
    }

    private fun show(line: Line, item: TransferBook.Item) {
        val status = item.status
        val who = holder.device(status.device)?.name ?: getString(R.string.unknown_device)
        val sending = status.direction == Direction.Sending
        val way = getString(if (sending) R.string.sending_to else R.string.receiving_from, who)
        val size = Formatter.formatShortFileSize(this, status.size)
        val state = when (status.phase) {
            TransferPhase.Running -> getString(R.string.done_of, Formatter.formatShortFileSize(this, status.done), size)
            TransferPhase.Done -> when {
                sending || item.moving -> size
                // Only a file that couldn't be moved has something to say.
                else -> status.detail ?: getString(R.string.in_downloads)
            }
            TransferPhase.Failed -> status.detail ?: getString(R.string.failed)
        }
        line.detail.text = getString(R.string.two_parts, way, state)
        line.bar.progress = if (status.size > 0) (status.done * 1_000 / status.size).toInt() else 0
    }

    private fun open(place: android.net.Uri, name: String) = try {
        startActivity(app.transfers.view(place, name))
    } catch (_: ActivityNotFoundException) {
        notice(getString(R.string.no_app_opens))
    }
}
