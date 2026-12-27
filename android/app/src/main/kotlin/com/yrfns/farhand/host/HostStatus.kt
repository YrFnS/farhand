package com.yrfns.farhand.host

import java.util.concurrent.CopyOnWriteArraySet

/** Which part of farhand does a job on this phone now, or would if a session asked for it. */
enum class Way {
    /** The helper that the setup script starts. It works in the background and through the lock screen. */
    Helper,

    /** What Android allows any app that has the permission. */
    App,

    /** Nothing: a permission is missing. See [HostSetup]. */
    None,
}

/** What a paired device can do here, all in all. */
enum class Level {
    /** Nothing: something in [HostSetup] that is needed is missing. */
    Off,

    /** What the owner allows on the phone alone. */
    Basic,

    /** With the helper, which takes USB debugging and a computer. */
    Full,
}

/** When something copied on this phone reaches the other device by itself. */
enum class ClipboardReading {
    /** Always, except what an app marks as secret. */
    Always,

    /**
     * When it was copied with a button that says "Copy" or "Cut". Android
     * shows that farhand has read the clipboard.
     */
    AfterCopyButton,

    /** Only while farhand is open on this phone. Pasting from the other device works anyway. */
    WhileOpen,
}

/** How well this phone can be controlled now. */
data class HostStatus(
    /** [Way.App] asks the owner first, unless [asksFirst] is false. */
    val screen: Way,
    val asksFirst: Boolean,
    val sound: Way,
    val touch: Way,
    val clipboard: ClipboardReading,
    /** False when Android hides farhand's notifications. Nothing can be controlled then. */
    val canShowNotice: Boolean,
) {
    val level: Level
        get() = when {
            !canShowNotice || screen == Way.None || touch == Way.None -> Level.Off
            screen == Way.Helper && touch == Way.Helper -> Level.Full
            else -> Level.Basic
        }
}

/** Called on any thread. Read the new status from the backend. */
fun interface HostStatusListener {
    fun changed(status: HostStatus)
}

/** Where the parts that Android starts and stops say that something changed. */
internal object HostChanges {
    private val listeners = CopyOnWriteArraySet<() -> Unit>()

    fun listen(listener: () -> Unit) {
        listeners.add(listener)
    }

    fun tell() = listeners.forEach { it() }
}
