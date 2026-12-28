package com.yrfns.farhand.viewer

import android.media.AudioManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Surface
import com.yrfns.farhand.core.AudioParams
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.CoreException
import com.yrfns.farhand.core.DeviceInfo
import com.yrfns.farhand.core.EndReason
import com.yrfns.farhand.core.InputSink
import com.yrfns.farhand.core.NO_SCREEN
import com.yrfns.farhand.core.PointerLook
import com.yrfns.farhand.core.PowerAct
import com.yrfns.farhand.core.Rights
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.ScreenShape
import com.yrfns.farhand.core.Stats
import com.yrfns.farhand.core.VideoParams
import com.yrfns.farhand.core.VideoRequest
import com.yrfns.farhand.core.Viewer
import com.yrfns.farhand.core.ViewerEvents
import com.yrfns.farhand.node.NodeHolder
import java.nio.ByteBuffer
import kotlin.concurrent.thread

/**
 * The connection behind the viewer's screen: one session after the other, for as long as the
 * owner wants to look at the device. For the main thread, except where it says so.
 */
class ViewerLink(
    private val holder: NodeHolder,
    private val network: ConnectivityManager,
    audio: AudioManager,
    private val device: String,
    panelRates: List<Float>,
    private val screen: Listener,
) : AutoCloseable {
    sealed interface State {
        data object Connecting : State
        data object Live : State
        /** Tried again by itself: a session that was lost, or a device that didn't answer yet. */
        class Waiting(val lost: Boolean) : State
        class Ended(val reason: EndReason) : State
    }

    /** All on the main thread. */
    interface Listener {
        fun state(state: State)
        fun welcome(info: DeviceInfo)
        fun rights(rights: Rights)
        fun screens(screens: List<Screen>)
        fun picture(params: VideoParams)
        /** The picture stopped and why, or null when it is back. */
        fun trouble(reason: String?)
        /** Nothing here decodes what the other device can send. */
        fun noDecoder()
        fun stats(stats: Stats)
        /** With a picture, `look` is only the closest one. */
        fun pointerLooks(look: PointerLook, picture: PointerPicture?)
        /** Which screen is this phone's own, or null for none. The first says that it could be. */
        fun ownScreen(screen: Int?)
        /** Whether the screen there is dark. The first says that it could be. */
        fun darkScreen(on: Boolean)
        fun say(text: String)
        /** What to ask for, without the codecs that failed here. Null until screens are known. */
        fun request(failed: Set<Codec>): VideoRequest?
        val sound: Boolean
    }

    private val main = Handler(Looper.getMainLooper())
    private val backoff = Backoff()
    private val connectAgain = Runnable { connect() }
    private val giveUpRest = Runnable { dropSession() }
    private val player = VideoPlayer(panelRates, PlayerEvents())
    private val speaker = SoundPlayer(audio)
    private val failedCodecs = mutableSetOf<Codec>()

    /** Counts sessions. The core's threads look at it, to drop what an old one still says. */
    @Volatile private var turn = 0
    @Volatile private var viewer: Viewer? = null
    private var welcomed = false
    private var mayControl = false
    private var surface = false
    private var active = false
    private var liveSince = 0L
    /** There was a picture since the owner last asked to connect. */
    private var wasLive = false

    var state: State = State.Connecting
        private set(value) {
            field = value
            screen.state(value)
        }

    private val networkBack = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            main.post { if (state is State.Waiting) connect() }
        }
    }

    init {
        thread(name = "decoders") { Decoders.load() }
        // Any network at all: devices may meet on a Wi-Fi without internet, or over a VPN.
        val any = NetworkRequest.Builder().removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build()
        network.registerNetworkCallback(any, networkBack)
    }

    /** Sends input if there is a session. One that just ended refuses, which is no news. */
    inline fun input(act: InputSink.() -> Unit) {
        try {
            sink?.act()
        } catch (_: CoreException) {
        }
    }

    @PublishedApi internal val sink: InputSink? get() = viewer.takeIf { mayControl }

    /** A session is open, even if nobody looks. */
    val connected get() = viewer != null

    /** The screen shows. */
    fun resume() {
        active = true
        main.removeCallbacks(giveUpRest)
        when {
            viewer != null -> live()
            // Somebody ended it. Going away and coming back doesn't change their mind.
            state !is State.Ended -> again()
        }
    }

    /** Nobody looks. The session stays for a while, without picture and sound. */
    fun pause() {
        active = false
        main.removeCallbacks(connectAgain)
        call {
            it.releaseAll()
            it.stopVideo()
        }
        sound(false)
        main.postDelayed(giveUpRest, REST_MILLIS)
    }

    /** Connects at once, also after the other side ended it. */
    fun again() {
        backoff.reset()
        wasLive = false
        connect()
    }

    /** The node came or went. */
    fun nodeChanged() {
        if (holder.node != null && active && viewer == null && state !is State.Ended) connect()
    }

    fun surface(new: Surface?) {
        surface = new != null
        if (new == null) {
            call { it.stopVideo() }
            player.detach()
        } else {
            player.attach(new)
            show()
        }
    }

    /** Asks for the picture, again when what is asked for changed. */
    fun show() {
        if (!surface || !welcomed || !active) return
        val request = screen.request(failedCodecs) ?: return
        call { it.startVideo(request) }
    }

    /** The owner changed what to ask for, so a decoder that failed before gets another chance. */
    fun showAnew() {
        failedCodecs.clear()
        show()
    }

    fun sound(on: Boolean) {
        call { it.setAudio(on) }
        if (!on) speaker.close()
    }

    fun pointerApart(apart: Boolean) = call { it.setPointerApart(apart) }

    fun ownScreen(shape: ScreenShape?) = call { it.setOwnScreen(shape) }
    fun darkScreen(on: Boolean) = call { it.setDarkScreen(on) }
    fun pickFiles() = call { it.pickFiles() }
    fun power(act: PowerAct) = call { it.power(act) }

    private fun connect() {
        main.removeCallbacks(connectAgain)
        if (!active || viewer != null) return
        state = State.Connecting
        val node = holder.node ?: return
        val mine = ++turn
        welcomed = false
        try {
            viewer = node.connect(device, Events(mine))
        } catch (e: CoreException) {
            screen.say(e.message.orEmpty())
            retry()
        }
    }

    private fun retry() {
        state = State.Waiting(wasLive)
        if (active) main.postDelayed(connectAgain, backoff.next())
    }

    private fun live() {
        if (!welcomed) return
        state = State.Live
        wasLive = true
        show()
        if (screen.sound) sound(true)
    }

    private fun ended(reason: EndReason) {
        if (welcomed) backoff.held(SystemClock.elapsedRealtime() - liveSince)
        dropSession()
        if (Backoff.retries(reason)) retry() else state = State.Ended(reason)
    }

    private fun dropSession() {
        turn++
        welcomed = false
        val old = viewer
        viewer = null
        old?.close()
        speaker.close()
    }

    private fun call(act: (Viewer) -> Unit) {
        try {
            viewer?.let(act)
        } catch (_: CoreException) {
            // The session just ended, which its events will say.
        }
    }

    override fun close() {
        active = false
        main.removeCallbacksAndMessages(null)
        network.unregisterNetworkCallback(networkBack)
        call { it.releaseAll() }
        dropSession()
        player.close()
    }

    /** From the player's and the core's threads. */
    private inner class PlayerEvents : VideoPlayer.Events {
        override fun shown(seq: Long) = call { it.shown(seq) }
        override fun keyFrameNeeded() = call { it.requestKeyFrame() }
        override fun decoderFailed(codec: Codec) {
            main.post {
                failedCodecs += codec
                if (failedCodecs.size < Codec.entries.size) show() else screen.noDecoder()
            }
        }
    }

    /** From the core's threads. */
    private inner class Events(private val mine: Int) : ViewerEvents {
        private fun onMain(act: () -> Unit) {
            main.post { if (mine == turn) act() }
        }

        override fun welcome(info: DeviceInfo, rights: Rights, screens: List<Screen>) = onMain {
            liveSince = SystemClock.elapsedRealtime()
            mayControl = rights.control
            screen.welcome(info)
            screen.rights(rights)
            screen.screens(screens)
            // Only now, so that the picture is asked for once.
            welcomed = true
            live()
        }

        override fun screens(screens: List<Screen>) = onMain { screen.screens(screens) }
        override fun rights(rights: Rights) = onMain {
            mayControl = rights.control
            screen.rights(rights)
        }

        override fun video(params: VideoParams) {
            if (mine != turn) return
            player.params(params)
            onMain {
                screen.trouble(null)
                screen.picture(params)
            }
        }

        override fun picture(seq: Long, key: Boolean, data: ByteBuffer) {
            if (mine == turn) player.picture(seq, key, data)
        }

        override fun videoStopped(reason: String) = onMain { screen.trouble(reason) }

        override fun audio(params: AudioParams) {
            if (mine == turn) speaker.params(params)
        }

        override fun audioPacket(data: ByteBuffer) {
            if (mine == turn) speaker.packet(data)
        }

        override fun audioStopped(reason: String) = onMain {
            speaker.close()
            if (screen.sound && active) screen.say(reason)
        }

        override fun stats(stats: Stats) = onMain { screen.stats(stats) }
        override fun pointer(look: PointerLook) = onMain { screen.pointerLooks(look, null) }
        override fun pointerPicture(width: Int, height: Int, hotX: Int, hotY: Int, scale: Int, data: ByteBuffer) {
            val picture = PointerPicture(width, height, hotX, hotY, scale, data)
            onMain { screen.pointerLooks(PointerLook.Arrow, picture) }
        }

        override fun ownScreen(screen: Int) = onMain { this@ViewerLink.screen.ownScreen(screen.takeIf { it != NO_SCREEN }) }
        override fun darkScreen(on: Boolean) = onMain { screen.darkScreen(on) }
        override fun refused(reason: String) = onMain { screen.say(reason) }
        override fun ended(reason: EndReason) = onMain { this@ViewerLink.ended(reason) }
    }

    private companion object {
        /** Coming back within this time finds the session still open. */
        const val REST_MILLIS = 5 * 60_000L
    }
}
