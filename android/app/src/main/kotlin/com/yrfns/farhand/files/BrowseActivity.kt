package com.yrfns.farhand.files

import android.content.Context
import android.content.Intent
import android.text.format.Formatter
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.LinearLayout.LayoutParams.MATCH_PARENT
import android.widget.LinearLayout.LayoutParams.WRAP_CONTENT
import android.widget.ListView
import android.widget.TextView
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Browser
import com.yrfns.farhand.core.CoreException
import com.yrfns.farhand.core.Folder
import com.yrfns.farhand.core.FolderEntry
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.TOUCH_DP
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.line
import com.yrfns.farhand.ui.pressable
import com.yrfns.farhand.ui.wide
import kotlin.concurrent.thread

/** Looks through the files of another device, one folder at a time, and fetches some. */
class BrowseActivity : FarhandActivity() {
    private val device get() = intent.getStringExtra(DEVICE).orEmpty()
    private var browser: Browser? = null
    private var folder = Folder("", null, emptyList(), false)
    private val picked = mutableSetOf<String>()

    /** What is being asked for, or was last. */
    private var path = ""

    /** Counts the questions: an answer to an older one is late. */
    private var asked = 0
    private var busy = false

    private lateinit var where: TextView
    private lateinit var said: TextView
    private lateinit var again: Button
    private lateinit var up: Button
    private lateinit var get: Button
    private val rows = Rows()
    private val goUp = OnBackInvokedCallback {
        // Behind the lock nothing moves unseen.
        if (showing) folder.parent?.let(::list) else finish()
    }
    private var backGoesUp = false

    override fun onOpen() {
        val name = holder.device(device)?.name ?: getString(R.string.unknown_device)
        page(getString(R.string.files_on, name), scrolls = false).apply {
            where = label("", 14f, R.color.ink_soft)
            up = button(getString(R.string.folder_up)) { folder.parent?.let(::list) }
            addView(
                line().apply {
                    addView(where, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
                    addView(up)
                },
                wide(start = 4),
            )
            said = label("").apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE }
            addView(said, wide(top = 12, start = 4))
            again = button(getString(R.string.try_again)) { list(path) }
            addView(again, wide(top = 8))
            addView(
                ListView(context).apply {
                    adapter = rows
                    divider = null
                    // The boxes in the rows take the focus themselves.
                    itemsCanFocus = true
                },
                LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f).apply { topMargin = dp(8) },
            )
            get = button("", main = true, press = ::fetch)
            addView(get, wide(top = 8))
        }
        val node = holder.node
        if (node == null) return show(getString(R.string.node_starting))
        try {
            browser = node.browse(device)
            list("")
        } catch (e: CoreException) {
            show(e.message.orEmpty())
        }
    }

    override fun onDestroy() {
        browser?.close()
        super.onDestroy()
    }

    private fun list(to: String) {
        path = to
        ask({ it.list(to) }) { found ->
            folder = found
            picked.clear()
            rows.notifyDataSetChanged()
            show(
                when {
                    found.cut -> getString(R.string.folder_cut, found.entries.size)
                    found.entries.isEmpty() -> getString(R.string.nothing_in_here)
                    else -> null
                },
            )
        }
    }

    private fun fetch() {
        val paths = picked.toList()
        ask({ it.fetch(paths) }) {
            startActivity(Intent(this, TransfersActivity::class.java))
            finish()
        }
    }

    /** Asks away from the main thread, as the other device may take a while. */
    private fun <T> ask(question: (Browser) -> T, done: (T) -> Unit) {
        val browser = browser ?: return
        val mine = ++asked
        busy = true
        show(getString(R.string.asking, holder.device(device)?.name ?: getString(R.string.unknown_device)))
        thread(name = "browse") {
            val answer = try {
                Result.success(question(browser))
            } catch (e: CoreException) {
                Result.failure(e)
            }
            runOnUiThread {
                if (mine != asked || isDestroyed) return@runOnUiThread
                busy = false
                answer.fold(done) { show(it.message.orEmpty(), failed = true) }
            }
        }
    }

    private fun show(text: String?, failed: Boolean = false) {
        where.text = folder.path.ifEmpty { getString(R.string.pick_place) }
        said.text = text.orEmpty()
        said.visibility = if (text == null) View.GONE else View.VISIBLE
        again.visibility = if (failed) View.VISIBLE else View.GONE
        up.visibility = if (folder.parent != null) View.VISIBLE else View.GONE
        up.isEnabled = !busy
        get.visibility = if (picked.isEmpty()) View.GONE else View.VISIBLE
        get.isEnabled = !busy
        get.text = resources.getQuantityString(R.plurals.get_picked, picked.size, picked.size)
        backGoesUp(folder.parent != null)
    }

    private fun backGoesUp(on: Boolean) {
        if (on == backGoesUp) return
        backGoesUp = on
        if (on) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, goUp)
        else onBackInvokedDispatcher.unregisterOnBackInvokedCallback(goUp)
    }

    private fun pick(entry: FolderEntry, on: Boolean) {
        if (on) picked += entry.path else picked -= entry.path
        get.visibility = if (picked.isEmpty()) View.GONE else View.VISIBLE
        get.text = resources.getQuantityString(R.plurals.get_picked, picked.size, picked.size)
    }

    private inner class Rows : BaseAdapter() {
        override fun getCount() = folder.entries.size
        override fun getItem(position: Int) = folder.entries[position]
        override fun getItemId(position: Int) = position.toLong()

        override fun getView(position: Int, old: View?, parent: ViewGroup): View {
            val row = old as? Row ?: Row(parent.context)
            return row.apply { show(getItem(position)) }
        }
    }

    /** A box to pick with, and the name, which opens a folder. Places can only be opened. */
    private inner class Row(context: Context) : LinearLayout(context) {
        private val box = CheckBox(context).apply {
            minimumWidth = dp(TOUCH_DP)
            minimumHeight = dp(TOUCH_DP)
        }
        private val name = label("")
        private val detail = label("", 14f, R.color.ink_soft)

        init {
            orientation = HORIZONTAL
            minimumHeight = dp(TOUCH_DP)
            gravity = android.view.Gravity.CENTER_VERTICAL
            addView(box)
            addView(name, LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
            addView(detail)
        }

        fun show(entry: FolderEntry) {
            name.text = entry.name
            detail.text = if (entry.folder) getString(R.string.folder) else Formatter.formatShortFileSize(context, entry.size)
            box.visibility = if (folder.path.isEmpty()) View.GONE else View.VISIBLE
            box.setOnCheckedChangeListener(null)
            box.isChecked = entry.path in picked
            box.contentDescription = getString(R.string.pick_file, entry.name)
            box.setOnCheckedChangeListener { _, on -> pick(entry, on) }
            pressable { if (entry.folder) { if (!busy) list(entry.path) } else box.toggle() }
        }
    }

    companion object {
        private const val DEVICE = "device"

        fun intent(context: Context, device: String): Intent =
            Intent(context, BrowseActivity::class.java).putExtra(DEVICE, device)
    }
}
