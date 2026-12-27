package com.yrfns.farhand.ui

import android.app.Activity
import android.app.AlertDialog
import android.app.Dialog
import android.os.Bundle
import android.os.CancellationSignal
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Toast
import com.yrfns.farhand.FarhandApp
import com.yrfns.farhand.R
import com.yrfns.farhand.node.Approvals
import com.yrfns.farhand.node.NodeEvent

/**
 * What every screen of the app does: stay covered until the owner unlocked it, and ask when a
 * device wants to connect.
 */
abstract class FarhandActivity : Activity(), Approvals.Asker {
    internal val app get() = application as FarhandApp
    internal val holder get() = app.node

    /** What the screen shows. Out of sight, and out of reach of keys, while the app is locked. */
    protected lateinit var root: FrameLayout
        private set
    private lateinit var frame: FrameLayout
    private var cover: View? = null
    private val dialogs = mutableListOf<Dialog>()
    private var question: CancellationSignal? = null
    /** Whether the owner was asked since this screen came up. */
    private var asked = false
    private val asks = mutableMapOf<Long, AlertDialog>()
    private var opened = false
    protected var showing = false
        private set
    private val watcher: (NodeEvent) -> Unit = { event ->
        if (event is NodeEvent.Notice) notice(event.text)
        onNode(event)
    }

    /** Builds the screen, once, when it may be seen for the first time. */
    protected abstract fun onOpen()
    /** The screen shows and is unlocked. */
    protected open fun onShow() = Unit
    protected open fun onHide() = Unit
    protected open fun onNode(event: NodeEvent) = Unit

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android 15 does this by itself. Older ones need to be told, to look the same.
        window.setDecorFitsSystemWindows(false)
        // Another app could paint its own words over a switch or a question to get a tap.
        window.setHideOverlayWindows(true)
        root = FrameLayout(this)
        frame = FrameLayout(this).apply { addView(root) }
        setContentView(frame)
    }

    override fun onStart() {
        super.onStart()
        setRecentsScreenshotEnabled(!app.prefs.lockOpening)
        asked = false
        if (app.lock.open()) show() else coverUp()
    }

    override fun onResume() {
        super.onResume()
        // Android takes its question away again when the app isn't in front yet. Asked once: after
        // a no there is the button.
        if (cover == null || asked) return
        asked = true
        askOwner()
    }

    override fun onDestroy() {
        dialogs.forEach { it.dismiss() }
        super.onDestroy()
    }

    override fun onStop() {
        question?.cancel()
        question = null
        if (showing) {
            showing = false
            holder.unwatch(watcher)
            app.approvals.hidden(this)
            onHide()
        }
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && showing) app.host.inFront()
    }

    private fun show() {
        cover?.let { frame.removeView(it) }
        cover = null
        root.visibility = View.VISIBLE
        if (!opened) {
            opened = true
            onOpen()
        }
        if (showing || isFinishing) return
        showing = true
        holder.watch(watcher)
        app.approvals.shown(this)
        onShow()
    }

    /** Hides what is there and asks for the owner. */
    private fun coverUp() {
        root.visibility = View.INVISIBLE
        dialogs.forEach { it.dismiss() }
        dialogs.clear()
        if (cover == null) {
            val panel = column().apply {
                gravity = Gravity.CENTER
                setBackgroundColor(getColor(R.color.page))
                isClickable = true
                addView(label(getString(R.string.locked), 20f, bold = true), LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
                addView(
                    button(getString(R.string.unlock), main = true, press = ::askOwner),
                    LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = dp(20) },
                )
            }
            cover = panel
            frame.addView(panel, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        }
    }

    private fun askOwner() {
        if (question != null) return
        question = app.lock.ask(this, getString(R.string.unlock_title)) { yes ->
            question = null
            if (yes && !isFinishing) show()
        }
    }

    /** Shows a dialog that goes when the app locks. */
    fun present(dialog: Dialog) {
        if (!showing || isFinishing) return
        dialogs.removeAll { !it.isShowing }
        dialogs += dialog
        dialog.show()
    }

    override fun ask(id: Long, name: String) {
        if (id in asks || isFinishing) return
        val dialog = AlertDialog.Builder(this)
            .setTitle(getString(R.string.ask_title, name))
            .setMessage(R.string.ask_text)
            .setPositiveButton(R.string.allow) { _, _ -> app.approvals.answer(id, true) }
            .setNegativeButton(R.string.deny) { _, _ -> app.approvals.answer(id, false) }
            .setCancelable(false)
            .create()
        asks[id] = dialog
        dialog.show()
        // Another app can't put something else over the question to get a yes.
        dialog.window?.decorView?.filterTouchesWhenObscured = true
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).filterTouchesWhenObscured = true
    }

    override fun over(id: Long) {
        asks.remove(id)?.dismiss()
    }

    internal fun notice(text: String) {
        if (text.isNotEmpty()) Toast.makeText(this, text, Toast.LENGTH_LONG).show()
    }

    /** A page under a title, which scrolls unless what is in it does. Returns the column to fill. */
    protected fun page(title: CharSequence, back: Boolean = true, vararg actions: View, scrolls: Boolean = true): LinearLayout {
        val bar = line().apply {
            setPaddingRelative(dp(if (back) 4 else 20), dp(8), dp(8), dp(8))
            if (back) addView(iconButton(R.drawable.ic_back, getString(R.string.back), ::finish))
            addView(
                label(title, 22f, bold = true).apply { isAccessibilityHeading = true },
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = dp(4) },
            )
            actions.forEach { addView(it) }
        }
        val body = column().apply { setPaddingRelative(dp(16), 0, dp(16), dp(if (scrolls) 32 else 16)) }
        val content = if (!scrolls) body else ScrollView(this).apply {
            isFillViewport = true
            clipToPadding = false
            addView(body, ViewGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        val whole = column().apply {
            addView(bar, wide())
            addView(content, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            setOnApplyWindowInsetsListener { view, insets ->
                val free = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime(),
                )
                view.setPadding(free.left, free.top, free.right, free.bottom)
                WindowInsets.CONSUMED
            }
        }
        root.addView(whole, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        // Android tells only views that are there from the start where its bars are.
        whole.requestApplyInsets()
        return body
    }
}
