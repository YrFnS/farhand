package com.yrfns.farhand.core

import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList

/** Looks at a device and writes down what it was told. */
internal class Look(val onWelcome: () -> Unit = {}) : ViewerEvents {
    val heard = CopyOnWriteArrayList<Any>()

    @Volatile var viewer: Viewer? = null
    @Volatile var pictures = 0
    @Volatile var keys = 0
    @Volatile var wrong: String? = null

    inline fun <reified T : Any> hears(what: String, crossinline which: (T) -> Boolean): T =
        await(what, { heard }) { heard.filterIsInstance<T>().firstOrNull { which(it) } }

    override fun welcome(info: DeviceInfo, rights: Rights, screens: List<Screen>) {
        onWelcome()
        heard.add(listOf(info, rights, screens))
    }
    override fun screens(screens: List<Screen>) = Unit
    override fun rights(rights: Rights) { heard += rights }
    override fun video(params: VideoParams) { heard += params }
    override fun picture(seq: Long, key: Boolean, data: ByteBuffer) {
        if (pictures == 0 && !key) wrong = "the first picture isn't a key frame"
        for (at in 1 until data.limit()) {
            if (data.get(at) != Pictures.content(0, at)) wrong = "picture $seq is damaged at $at"
        }
        pictures++
        if (key) keys++
        viewer?.shown(seq)
    }
    override fun videoStopped(reason: String) { heard += "videoStopped $reason" }
    override fun audio(params: AudioParams) = Unit
    override fun audioPacket(data: ByteBuffer) = Unit
    override fun audioStopped(reason: String) { heard += "audioStopped $reason" }
    override fun stats(stats: Stats) { heard += stats }
    override fun pointer(look: PointerLook) { heard += look }
    override fun pointerPicture(width: Int, height: Int, hotX: Int, hotY: Int, scale: Int, data: ByteBuffer) = Unit
    override fun ownScreen(screen: Int) { heard += "own screen $screen" }
    override fun darkScreen(on: Boolean) { heard += "dark $on" }
    override fun refused(reason: String) { heard += "refused $reason" }
    override fun ended(reason: EndReason) { heard += "ended $reason" }
}
