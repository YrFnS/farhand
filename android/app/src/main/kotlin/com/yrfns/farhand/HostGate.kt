package com.yrfns.farhand

import android.content.Context
import android.content.Intent
import com.yrfns.farhand.core.ClipboardContent
import com.yrfns.farhand.core.HostBackend

/** What the app needs from the part that lets this phone be controlled. Called on the main thread. */
interface HostGate {
    /**
     * One way to show the screen, touch it or share the clipboard, and whether it works now.
     * `step` is what makes it work.
     */
    class Route(val name: String, val detail: String, val works: Boolean, val step: Step? = null)

    /**
     * Something the owner can switch on, and why. Asked for with `permission` if there is one and
     * Android still asks, else with the system screen `intent`. With neither it is only told.
     * `full` ones need a computer, and the phone can be controlled without them.
     */
    class Step(
        val title: String,
        val reason: String,
        val permission: String?,
        val intent: Intent?,
        val full: Boolean = false,
    )

    /** Whether something is on, and what that means now. */
    class Toggle(val on: Boolean, val detail: String)

    val backend: HostBackend
    /** How much another device can do here now, and what that means. */
    fun level(): Route
    fun routes(): List<Route>
    fun missing(): List<Step>

    /** The names of what the phone alone can still allow, what is needed first. Empty when all is there. */
    fun lacks(): List<String>

    /** What went wrong last on this phone, in a sentence, or null. */
    fun problem(): String?

    /** What this phone can do and what went wrong, for whoever mends farhand. Not on the main thread. */
    fun report(): String

    /** Called whenever [routes] or [missing] may have changed, on any thread. */
    fun watch(changed: () -> Unit)

    /**
     * The names of the devices that control this phone now, for the notice that always shows it.
     * Empty when none does. `stop` ends all of it.
     */
    fun controlledBy(names: List<String>, stop: () -> Unit)

    /** The owner switched "stay reachable", which also means after the phone was restarted. */
    fun stayReachable(on: Boolean)

    /** Whether the helper starts again after a restart without a computer. Only a computer can turn it on. */
    fun helperReturn(): Toggle

    /** Turns [helperReturn] off, and forgets the key that it takes. */
    fun endHelperReturn()

    /** A screen of the app is in front, so Android lets the app see what was copied. */
    fun inFront()

    /** What is on the clipboard now, or null, on the main thread. A large picture takes a while. */
    fun readClipboard(done: (ClipboardContent?) -> Unit)

    /** Shows a screen of the app over others, where Android allows that. It says nothing if not. */
    fun open(intent: Intent)
}

/** The one line to change when the phone can be controlled. */
fun hostGate(context: Context): HostGate = PhoneGate(context)
