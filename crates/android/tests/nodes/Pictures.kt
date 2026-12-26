package com.yrfns.farhand.core

import java.nio.ByteBuffer

/** A made-up picture every 10 ms. Its bytes say which one it is. */
internal class Pictures(private val hands: MutableList<String>, request: VideoRequest) : VideoSource {
    private val data = ByteBuffer.allocateDirect(60_000)
    private var made = 0
    private var key = true
    private val params =
        VideoParams(request.screen, request.codecs.first(), 320, 200, request.maxFps)

    override fun params() = params
    override fun next(timeoutUs: Long): EncodedPicture {
        Thread.sleep(10)
        val size = 20_000 + made % 7 * 5_000
        data.clear().limit(size)
        for (at in 0 until size) data.put(at, content(made, at))
        val captured = System.nanoTime() - 3_000_000
        return EncodedPicture(data, key, captured, captured + 2_000_000)
            .also { made++; key = false }
    }
    override fun requestKeyFrame() { key = true }
    override fun setBitrate(kbps: Int) = Unit
    override fun setPaused(paused: Boolean) = Unit
    override fun close() { hands += "picture closed" }

    companion object {
        fun content(picture: Int, at: Int) = if (at == 0) picture.toByte() else (at * 31).toByte()
    }
}
