package com.yrfns.farhand

import android.content.Context
import android.content.Intent
import com.yrfns.farhand.core.AudioSource
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.Clipboard
import com.yrfns.farhand.core.HostBackend
import com.yrfns.farhand.core.InputSink
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.VideoSource

/** What the app needs from the part that lets this phone be controlled. Called on the main thread. */
interface HostGate {
    /** One way to show the screen, touch it or share the clipboard, and whether it works now. */
    class Route(val name: String, val detail: String, val works: Boolean)

    /**
     * Something the owner can switch on, and why. Asked for with `permission` if there is one and
     * Android still asks, else with the system screen `intent`. With neither it is only told.
     */
    class Step(val title: String, val reason: String, val permission: String?, val intent: Intent?)

    val backend: HostBackend
    fun routes(): List<Route>
    fun missing(): List<Step>

    /** Called whenever [routes] or [missing] may have changed, on any thread. */
    fun watch(changed: () -> Unit)

    /**
     * The names of the devices that control this phone now, for the notice that always shows it.
     * Empty when none does. `stop` ends all of it.
     */
    fun controlledBy(names: List<String>, stop: () -> Unit)

    /** The owner switched "stay reachable", which also means after the phone was restarted. */
    fun stayReachable(on: Boolean)

    /** A screen of the app is in front, so Android lets the app see what was copied. */
    fun inFront()

    /** Hands the phone's clipboard to the core even if it didn't change. False when it's empty. */
    fun sendClipboard(): Boolean
}

/** The one line to change when the phone can be controlled. */
fun hostGate(context: Context): HostGate = NoHost

/** A phone that only looks at others. */
private object NoHost : HostGate, HostBackend {
    override val backend: HostBackend get() = this
    override fun routes() = emptyList<HostGate.Route>()
    override fun missing() = emptyList<HostGate.Step>()
    override fun watch(changed: () -> Unit) = Unit
    override fun controlledBy(names: List<String>, stop: () -> Unit) = Unit
    override fun stayReachable(on: Boolean) = Unit
    override fun inFront() = Unit
    override fun sendClipboard() = false

    override fun screens(): List<Screen> = emptyList()
    override fun openVideo(request: VideoRequest): VideoSource = no()
    override fun openInput(): InputSink = no()
    override fun openAudio(): AudioSource = no()
    override fun clipboard(): Clipboard? = null

    private fun no(): Nothing =
        throw BackendException(BackendException.Kind.Unsupported, "This phone can't be controlled in this version.")
}
