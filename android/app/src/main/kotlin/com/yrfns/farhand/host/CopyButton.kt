package com.yrfns.farhand.host

import android.app.LocaleManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.PixelFormat
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent

/**
 * Reads the clipboard after a press of "Copy". Android shows the clipboard
 * only to the app whose window has the focus, so a window of one pixel takes
 * it for a moment and gives it back.
 */
internal class CopyButton(private val service: TouchService) {
    private val main = Handler(Looper.getMainLooper())
    private var window: View? = null

    fun clicked(event: AccessibilityEvent) {
        if (!watching()) return
        val said = event.text + listOf(event.contentDescription)
        val names = listOf(android.R.string.copy, android.R.string.cut).map { inPhonesLanguage().getString(it) }
        // The app that was pressed puts it there after this event.
        if (isCopy(said, names)) main.postDelayed(::look, SETTLE_MILLIS)
    }

    /** Other apps' buttons speak it, also where farhand was set to another one. */
    private fun inPhonesLanguage(): Context {
        val languages = service.getSystemService(LocaleManager::class.java).systemLocales
        return service.createConfigurationContext(Configuration().apply { setLocales(languages) })
    }

    /** On the main thread. */
    fun look() {
        if (window != null) return
        val manager = service.getSystemService(WindowManager::class.java)
        val view = object : View(service) {
            override fun onWindowFocusChanged(focused: Boolean) {
                if (!focused) return
                main.post {
                    try {
                        read()
                    } catch (e: RuntimeException) {
                        HostReport.note("the copy button", e)
                    }
                    close()
                }
            }
        }
        val place = WindowManager.LayoutParams(
            1,
            1,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            // The keyboard stays as it is, and touches go to what is below.
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM,
            PixelFormat.TRANSLUCENT,
        ).apply { gravity = Gravity.TOP or Gravity.START }
        window = view
        try {
            manager.addView(view, place)
        } catch (e: RuntimeException) {
            // The service was switched off a moment ago, or this phone allows no such window.
            HostReport.note("the copy button", e)
            window = null
            return
        }
        main.postDelayed(::close, PATIENCE_MILLIS)
    }

    private fun read() {
        val clip = service.getSystemService(ClipboardManager::class.java).primaryClip ?: return
        onCopy?.invoke(service, clip)
    }

    private fun close() {
        val view = window ?: return
        window = null
        try {
            service.getSystemService(WindowManager::class.java).removeView(view)
        } catch (_: IllegalArgumentException) {
            // Android took it away together with the service.
        }
    }

    internal companion object {
        /** Whether a copy matters: a session may want it, and nothing better reads it. */
        @Volatile
        var watching: () -> Boolean = { false }

        @Volatile
        var onCopy: ((Context, ClipData) -> Unit)? = null

        private const val SETTLE_MILLIS = 150L
        private const val PATIENCE_MILLIS = 500L

        fun isCopy(said: List<CharSequence?>, names: List<String>): Boolean =
            said.any { text -> names.any { it.equals(text?.toString()?.trim(), ignoreCase = true) } }
    }
}
