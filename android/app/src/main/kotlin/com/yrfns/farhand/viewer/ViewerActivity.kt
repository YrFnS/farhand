package com.yrfns.farhand.viewer

import android.content.Context
import android.content.Intent
import android.media.AudioManager
import android.net.ConnectivityManager
import android.os.Bundle
import android.os.SystemClock
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import android.window.OnBackInvokedDispatcher
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.DeviceInfo
import com.yrfns.farhand.core.Platform
import com.yrfns.farhand.core.PointerLook
import com.yrfns.farhand.core.Rights
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.Stats
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.files.SendActivity
import com.yrfns.farhand.files.sendClipboard
import com.yrfns.farhand.input.GestureSizes
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.input.TouchMode
import com.yrfns.farhand.node.LocalNetwork
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label

/** The other device's screen, whole, and everything to control it with. Joins the parts. */
class ViewerActivity : FarhandActivity(), ViewerLink.Listener {
    private val device get() = intent.getStringExtra(DEVICE).orEmpty()
    private val name get() = holder.device(device)?.name ?: getString(R.string.unknown_device)

    private lateinit var link: ViewerLink
    private lateinit var stage: Stage
    private lateinit var hands: RemoteHands
    private lateinit var pointer: PointerInput
    private lateinit var keyboard: KeyboardInput
    private lateinit var keyRow: KeyRow
    private lateinit var writing: Writing
    private lateinit var toolbar: Toolbar
    private lateinit var buttons: ViewerButtons
    private lateinit var veil: Veil
    private lateinit var statsView: TextView
    private var quality: Quality? = null
    private lateinit var remote: RemoteScreens
    private lateinit var dark: DarkSwitch
    private var params: VideoParams? = null
    private var platform: Platform? = null
    /** Chosen by hand for this device, or null for what suits it. */
    private var chosenMode: TouchMode? = null
    private var backAt = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Made anew after Android ended the app. Whoever comes back starts from the list.
        if (savedInstanceState != null) return finish()
        volumeControlStream = AudioManager.STREAM_MUSIC
        window.attributes = window.attributes.apply {
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        }
        onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, ::back)
    }

    override fun onOpen() {
        val rates = panelRates(display)
        val network = getSystemService(ConnectivityManager::class.java)
        link = ViewerLink(holder, network, getSystemService(AudioManager::class.java), device, rates, this)
        remote = RemoteScreens(this, link, app.prefs) { look(it, again = true) }
        stage = Stage(this) { link.surface(it?.surface) }.also(remote::follow)
        val sticky = StickyKeys { usage, down -> link.input { key(usage, down) } }
        keyboard = KeyboardInput(this, link, sticky) { keyRow.composing(it) }
        keyRow = KeyRow(this, keyboard) { key -> link.input { system(key) } }.apply { visibility = View.GONE }
        writing = Writing(window, keyboard, keyRow) { stage.post(::cover) }
        hands = RemoteHands(stage, link, sticky, ::switchScreen, keyboard::startOver)
        val sizes = GestureSizes(
            resources.displayMetrics.density, app.prefs.pointerSpeedPercent / 100f, app.prefs.reverseScroll,
        )
        pointer = PointerInput(stage, sizes, hands, ::captureMouse)
        stage.pointer = pointer
        stage.settled = ::sharpen
        keyboard.setOnCapturedPointerListener { _, event -> pointer.captured(event) }
        toolbar = Toolbar(this) { keyboard.releasePointerCapture() }
        buttons = ViewerButtons(toolbar, Actions())
        dark = DarkSwitch(this, link, buttons)
        veil = Veil(this)
        statsView = label("", 12f, R.color.viewer_text).apply {
            setBackgroundColor(getColor(R.color.viewer_panel))
            setPaddingRelative(dp(8), dp(4), dp(8), dp(4))
            visibility = View.GONE
        }
        lay()
        showMode()
        buttons.sound(app.prefs.sound)
    }

    private fun lay() {
        val whole = FrameLayout(this)
        whole.addView(stage, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        whole.addView(keyboard, FrameLayout.LayoutParams(1, 1))
        whole.addView(statsView, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.START))
        whole.addView(veil, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        whole.addView(keyRow, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        whole.addView(toolbar, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP))
        root.addView(whole, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        whole.setOnApplyWindowInsetsListener { _, insets ->
            arrange(whole, insets)
            WindowInsets.CONSUMED
        }
        keyRow.addOnLayoutChangeListener { _, _, top, _, bottom, _, oldTop, _, oldBottom ->
            if (bottom - top != oldBottom - oldTop) stage.post(::cover)
        }
        whole.requestApplyInsets()
        fullScreen()
    }

    /** The picture stays clear of the camera's hole, and of the phone's keyboard once it's up. */
    private fun arrange(whole: FrameLayout, insets: WindowInsets) {
        val hole = insets.getInsets(WindowInsets.Type.displayCutout())
        whole.setPadding(hole.left, hole.top, hole.right, hole.bottom)
        val ime = insets.getInsets(WindowInsets.Type.ime()).bottom
        (keyRow.layoutParams as FrameLayout.LayoutParams).bottomMargin = maxOf(0, ime - hole.bottom)
        writing.height(ime)
        stage.post(::cover)
    }

    private fun cover() {
        val margin = (keyRow.layoutParams as FrameLayout.LayoutParams).bottomMargin
        val row = if (keyRow.visibility == View.VISIBLE) keyRow.height else 0
        stage.covered((margin + row).toFloat(), hands.pointer)
    }

    override fun onShow() {
        // Out of sight behind the lock it lost the focus.
        keyboard.requestFocus()
        if (link.connected || link.state is ViewerLink.State.Ended) link.resume() else connect()
    }

    /** Also after the session ended while the app was away, so the owner may be asked again. */
    private fun connect() {
        val again = Veil.Choice(R.string.connect, ::connect)
        veil.show(getString(R.string.connect_to, name), null, again, Veil.Choice(R.string.close, ::finish))
        app.lock.beforeConnecting(this, getString(R.string.connect_to, name)) { if (showing) link.resume() }
    }

    override fun onHide() {
        letGo()
        link.pause()
    }

    override fun onDestroy() {
        if (::link.isInitialized) link.close()
        super.onDestroy()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!::link.isInitialized) return
        if (hasFocus) fullScreen() else letGo()
    }

    private fun fullScreen() {
        window.insetsController?.apply {
            systemBarsBehavior = BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsets.Type.systemBars())
        }
    }

    /** Nothing stays pressed over there while this screen gets no events. */
    private fun letGo() {
        pointer.stop()
        keyboard.letGo()
        link.input { releaseAll() }
        keyboard.sticky.forget()
    }

    override fun onNode(event: NodeEvent) {
        if (event != NodeEvent.State) return
        link.nodeChanged()
        val failed = holder.state as? NodeHolder.State.Failed ?: return
        veil.show(getString(R.string.node_failed), failed.reason, Veil.Choice(R.string.close, ::finish))
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val live = showing && ::link.isInitialized && link.state == ViewerLink.State.Live
        return (live && keyboard.hardware(event)) || super.dispatchKeyEvent(event)
    }

    private fun back() {
        val now = SystemClock.uptimeMillis()
        // The other device got that one.
        if (::pointer.isInitialized && now - pointer.mouseBackAt < MOUSE_BACK_MILLIS) return
        if (!::link.isInitialized || now - backAt < BACK_MILLIS || link.state != ViewerLink.State.Live) return finish()
        backAt = now
        toolbar.open()
        notice(getString(R.string.back_again))
    }

    /** Whether the phone's screen stays on although nobody touches it. */
    private fun lit(lit: Boolean) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (lit) window.addFlags(flag) else window.clearFlags(flag)
    }

    // What the link says.

    override fun state(state: ViewerLink.State) {
        // Not while it waits or has ended: nobody may be there any more, and the lock has to start.
        lit(state == ViewerLink.State.Connecting || state == ViewerLink.State.Live)
        val close = Veil.Choice(R.string.close, ::finish)
        when (state) {
            ViewerLink.State.Connecting ->
                veil.show(getString(R.string.connecting_to, name), getString(R.string.connecting_help), close)
            is ViewerLink.State.Waiting -> {
                val what = if (state.lost) R.string.connection_lost else R.string.no_answer
                val why = if (LocalNetwork.missing(this)) R.string.network_needed else R.string.trying_again
                val wake = Veil.Choice(R.string.wake) { wake(device, name) }.takeIf { holder.device(device)?.canWake == true }
                veil.show(getString(what, name), getString(why), *listOfNotNull(wake, close).toTypedArray())
            }
            is ViewerLink.State.Ended ->
                veil.show(endText(state.reason, name), null, Veil.Choice(R.string.connect_again, link::again), close)
            ViewerLink.State.Live -> when {
                hands.screen == null -> trouble(getString(R.string.no_screens))
                // A phone may first have to ask its owner, and black tells nobody that.
                else -> veil.show(getString(R.string.waiting_for_picture), getString(R.string.waiting_help), close)
            }
        }
        if (state != ViewerLink.State.Live) {
            statsView.visibility = View.GONE
            pointer.stop()
            keyboard.sticky.forget()
        }
    }

    override fun welcome(info: DeviceInfo) {
        remote.own.newSession()
        dark.newSession()
        keyRow.host(info.platform)
        platform = info.platform
        // A phone or tablet is made for fingers. On a PC they have to stand in for a mouse.
        pointer.mode = chosenMode ?: if (info.platform == Platform.Android) TouchMode.Touch else app.prefs.touchMode
        showMode()
        if (quality == null) quality = holder.ask { it.settings }?.let { Quality.of(this, it, remote.own) }
    }

    override fun rights(rights: Rights) {
        buttons.rights(rights, isPc = platform != Platform.Android)
        dark.allowed = rights.control
        remote.own.allowed = rights.control
        buttons.screens(remote.several)
        hands.drawPointer(rights.control && platform != Platform.Android && app.prefs.drawPointer)
    }

    override fun pointerLooks(look: PointerLook, picture: PointerPicture?) = hands.pointerLooks(look, picture)

    override fun screens(screens: List<Screen>) {
        val old = hands.screen
        remote.all = screens
        val now = screens.firstOrNull { it.id == old?.id } ?: screens.firstOrNull { it.primary } ?: screens.firstOrNull()
        buttons.screens(remote.several)
        hands.screen = now
        if (now == null) trouble(getString(R.string.no_screens)) else look(now, again = now != old)
    }

    override fun ownScreen(screen: Int?) {
        remote.own(screen, hands.screen)
        buttons.screens(remote.several)
    }

    override fun darkScreen(on: Boolean) = dark.told(on)

    private fun look(screen: Screen, again: Boolean) {
        hands.screen = screen
        if (params?.screen != screen.id) stage.picture(screen.width, screen.height)
        if (again) link.show()
        if (pointer.mode == TouchMode.Trackpad) hands.placePointer()
    }

    override fun picture(params: VideoParams) {
        this.params = params
        stage.picture(params.width, params.height)
    }

    override fun trouble(reason: String?) {
        if (link.state != ViewerLink.State.Live) return
        if (reason == null) return veil.hide()
        val retry = Veil.Choice(R.string.try_again) {
            veil.hide()
            link.showAnew()
        }
        veil.show(getString(R.string.picture_stopped), reason, retry, Veil.Choice(R.string.close, ::finish))
    }

    override fun noDecoder() = trouble(getString(R.string.no_decoder))

    override fun stats(stats: Stats) {
        val on = app.prefs.showStats
        statsView.visibility = if (on) View.VISIBLE else View.GONE
        if (on) statsView.text = statsText(this, stats, params)
    }

    override fun say(text: String) = notice(text)

    override fun request(failed: Set<Codec>): VideoRequest? =
        hands.screen?.let { quality?.request(it, app.prefs.fitToPhone, failed) }

    /** Zoomed in, a picture of this phone's size would be stretched. */
    private fun sharpen() {
        val screen = hands.screen ?: return
        if (quality?.looksAt(stage.view.shownWidth, screen) == true && app.prefs.fitToPhone) link.show()
    }

    override val sound get() = app.prefs.sound

    // What the buttons do.

    private inner class Actions : ViewerButtons.Actions {
        override fun mode() {
            val next = TouchMode.entries[(pointer.mode.ordinal + 1) % TouchMode.entries.size]
            chosenMode = next
            pointer.mode = next
            if (next == TouchMode.Trackpad) hands.placePointer() else keyboard.releasePointerCapture()
            showMode()
            notice(getString(modeHelp(next)))
        }

        override fun keyboard() {
            writing.keyboard()
            toolbar.close()
        }

        override fun keys() {
            writing.keys()
            toolbar.close()
        }

        override fun screens() = remote.choose(hands.screen, ::notice)

        override fun quality() {
            quality?.choose(this@ViewerActivity, app.prefs, remote.own, link::showAnew)
        }

        override fun sound() {
            app.prefs.sound = !app.prefs.sound
            link.sound(app.prefs.sound)
            buttons.sound(app.prefs.sound)
        }

        override fun clipboard() = sendClipboard(device)

        override fun files() = startActivity(SendActivity.intent(this@ViewerActivity, device))
        override fun getFiles() = getFiles(link, device)
        override fun dark() = dark.press(name, platform)
        override fun power() = choosePower(link, name)

        override fun stats() {
            app.prefs.showStats = !app.prefs.showStats
            if (!app.prefs.showStats) statsView.visibility = View.GONE
        }

        override fun disconnect() = finish()
    }

    private fun switchScreen(step: Int) {
        val next = remote.beside(hands.screen, step) ?: return
        look(next, again = true)
        notice(next.name)
    }

    private fun captureMouse() {
        if (!toolbar.isOpen && !keyboard.hasPointerCapture()) keyboard.requestPointerCapture()
    }

    private fun showMode() = buttons.mode(getString(modeName(pointer.mode)))

    companion object {
        private const val DEVICE = "device"
        private const val BACK_MILLIS = 3_000L
        private const val MOUSE_BACK_MILLIS = 500L

        fun intent(context: Context, device: String): Intent =
            Intent(context, ViewerActivity::class.java).putExtra(DEVICE, device)
    }
}
