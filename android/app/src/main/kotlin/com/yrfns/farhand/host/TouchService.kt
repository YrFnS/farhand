package com.yrfns.farhand.host

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.AccessibilityServiceInfo
import android.content.Intent
import android.view.accessibility.AccessibilityEvent

/**
 * farhand's accessibility service: it touches and types for the other device
 * when the helper isn't running. Android starts it again after a reboot. It
 * looks at one kind of event only, the press of a button, and only to notice
 * a press of "Copy".
 */
class TouchService : AccessibilityService() {
    private val copied = CopyButton(this)

    override fun onServiceConnected() {
        // Typing into the field that has the cursor, as a keyboard does.
        serviceInfo = serviceInfo.apply { flags = flags or AccessibilityServiceInfo.FLAG_INPUT_METHOD_EDITOR }
        running = this
        HostStart.phoneIsUp(this)
        HostChanges.tell()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event?.eventType == AccessibilityEvent.TYPE_VIEW_CLICKED) copied.clicked(event)
    }

    override fun onInterrupt() = Unit

    internal fun lookAtClipboard() {
        mainExecutor.execute(copied::look)
    }

    override fun onUnbind(intent: Intent?): Boolean {
        gone()
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        gone()
        super.onDestroy()
    }

    private fun gone() {
        if (running !== this) return
        running = null
        HostChanges.tell()
    }

    internal companion object {
        /** Null while it is switched off in the phone's settings. */
        @Volatile
        var running: TouchService? = null
            private set

        /** Without the helper. False where it can't. */
        fun lock(): Boolean = running?.performGlobalAction(GLOBAL_ACTION_LOCK_SCREEN) == true
    }
}
