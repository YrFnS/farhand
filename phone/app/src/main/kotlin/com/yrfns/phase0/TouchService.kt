package com.yrfns.phase0

import android.accessibilityservice.AccessibilityService
import android.os.Handler
import android.os.Looper
import android.view.accessibility.AccessibilityEvent

/**
 * The accessibility half of the tests. Android starts it by itself after a reboot, which makes it
 * the place to find out whether capture can come back without anybody touching the phone's prompts.
 */
class TouchService : AccessibilityService() {
    private val handler = Handler(Looper.getMainLooper())

    override fun onServiceConnected() {
        running = this
        val memory = Memory(this)
        val boot = Phone.bootCount(this)
        if (memory.captureBoot !in 0 until boot) return
        memory.captureBoot = boot
        Results.add(this, "Phone was restarted. Android started this app's service; asking for the screen in 5 s")
        handler.postDelayed({ startActivity(ConsentActivity.intent(this)) }, SETTLE_MILLIS)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) = Unit

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        running = null
        super.onDestroy()
    }

    companion object {
        private const val SETTLE_MILLIS = 5_000L

        /** The running service, or null while it's switched off in the phone's settings. */
        var running: TouchService? = null
            private set
    }
}
