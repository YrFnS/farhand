package com.yrfns.farhand.core

import java.nio.ByteBuffer

// What the app gives the core. The core calls these from its own threads.

/** Hands on a screen. A session's viewer is one, and so is this phone. */
interface InputSink : AutoCloseable {
    /** `x` and `y` run from 0 to 1 across the screen. */
    fun pointerTo(screen: Int, x: Float, y: Float)
    fun pointerBy(dx: Float, dy: Float)
    fun button(button: PointerButton, down: Boolean)
    /** In notches of a wheel. Positive is right and down. */
    fun scroll(dx: Float, dy: Float)
    fun touch(id: Int, phase: TouchPhase, screen: Int, x: Float, y: Float)
    /** `usage` is the key's number on a USB keyboard, HID page 7. */
    fun key(usage: Int, down: Boolean)
    fun text(text: String)
    fun system(key: SystemKey)
    fun releaseAll()
}

/** Encoded pictures of this phone's screen. All calls come on one thread. */
interface VideoSource : AutoCloseable {
    fun params(): VideoParams
    /** The next picture, or null when nothing changed for `timeoutUs`. */
    fun next(timeoutUs: Long): EncodedPicture?
    fun requestKeyFrame()
    fun setBitrate(kbps: Int)
    fun setPaused(paused: Boolean)
}

/** This phone's sound. All calls come on one thread. */
interface AudioSource : AutoCloseable {
    fun params(): AudioParams
    fun next(timeoutUs: Long): EncodedSound?
}

fun interface OnClipboard {
    fun changed(content: ClipboardContent)
}

interface Clipboard {
    /** Calls `onChange` for each copy made on this phone from now on. */
    fun watch(onChange: OnClipboard)
    fun set(content: ClipboardContent)
    /** Offers files and folders for pasting, by their paths in this app's own folder. */
    fun setFiles(paths: Array<String>)
}

/** This phone's screen while it is dark. `close` locks the phone. */
interface Darkness : AutoCloseable {
    /** Waits until it isn't dark any more. Null where that was wanted, or else why, for people. */
    fun hold(): String?
    /** Lights it for someone who goes on, and locks nothing. */
    fun light()
}

/** This phone as a device to control. Throws [BackendException]. */
interface HostBackend {
    fun screens(): List<Screen>
    fun openVideo(request: VideoRequest): VideoSource
    fun openInput(): InputSink
    fun openAudio(): AudioSource
    fun clipboard(): Clipboard?
    /** Where a device that may browse finds this phone's files. It gets no further. */
    fun places(): List<Place>
    /** Shows nothing on this phone's own screen, while [openVideo] goes on as before. */
    fun darken(): Darkness
}

/** One call at a time. Return quickly. */
interface NodeEvents {
    fun approval(id: Long, device: String, name: String)
    fun approvalOver(id: Long)
    fun paired(device: PairedDevice)
    fun pairingFailed(reason: String)
    fun pairingClosed()
    fun devicesChanged()
    fun nearbyChanged()
    fun sessionStarted(session: SessionStatus)
    fun sessionEnded(id: Long, reason: EndReason)
    fun transfer(status: TransferStatus)
    /** A device that sees this phone and controls it wants files. Let them be picked, then send them. */
    fun filesWanted(device: String)
    fun notice(text: String)
}

/** `video` and `picture` come on one thread, `audioPacket` on another. */
interface ViewerEvents {
    fun welcome(info: DeviceInfo, rights: Rights, screens: List<Screen>)
    fun screens(screens: List<Screen>)
    fun rights(rights: Rights)
    fun video(params: VideoParams)
    /** `data` is good only until this returns. */
    fun picture(seq: Long, key: Boolean, data: ByteBuffer)
    fun videoStopped(reason: String)
    fun audio(params: AudioParams)
    fun audioPacket(data: ByteBuffer)
    fun audioStopped(reason: String)
    fun stats(stats: Stats)
    /** After [Viewer.setPointerApart], from a device that can tell. */
    fun pointer(look: PointerLook)
    /**
     * The same, from a device that only sees a picture of it: red, green, blue and how solid each
     * pixel is. `scale` is its screen's, in percent. `data` is good only until this returns.
     */
    fun pointerPicture(width: Int, height: Int, hotX: Int, hotY: Int, scale: Int, data: ByteBuffer)
    /**
     * Which of the screens is this phone's own, after [Viewer.setOwnScreen]. The first call, with
     * [NO_SCREEN], says that the other device can make one. One that can't never calls this.
     */
    fun ownScreen(screen: Int)
    /**
     * Whether the other device's own screen is dark, after [Viewer.setDarkScreen]. The first call,
     * with false, says that it has a way. One that hasn't never calls this.
     */
    fun darkScreen(on: Boolean)
    fun refused(reason: String)
    fun ended(reason: EndReason)
}
