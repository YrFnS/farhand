package com.yrfns.farhand.core

import java.lang.ref.WeakReference
import java.lang.reflect.Proxy
import java.nio.ByteBuffer

/** Any listener, as one function of the call's name and what came with it. */
internal inline fun <reified T> listener(
    crossinline heard: (name: String, with: List<Any?>) -> Unit,
): T = Proxy.newProxyInstance(T::class.java.classLoader, arrayOf(T::class.java)) { _, method, with ->
    heard(method.name, with.orEmpty().asList())
    null
} as T

private fun ByteBuffer.bytes() = ByteArray(remaining()).also { get(it) }.asList()

internal fun events() {
    val node = mutableListOf<List<Any?>>()
    nodeEvents(listener { name, with -> node += listOf(name) + with })
    val expected = listOf<List<Any?>>(
        listOf("approval", 1L, DEVICE, NAME),
        listOf("approvalOver", 1L),
        listOf("paired", PAIRED),
        listOf("pairingFailed", "wrong code"),
        listOf("pairingClosed"),
        listOf("devicesChanged"),
        listOf("nearbyChanged"),
        listOf("sessionStarted", SESSION),
        listOf("sessionEnded", -1L, EndReason.Unpaired),
        listOf("transfer", transfer(TransferPhase.Running, null)),
        listOf("filesWanted", DEVICE),
        listOf("notice", "disk full"),
    )
    same(expected, node)

    val viewer = mutableListOf<List<Any?>>()
    viewerEvents(listener { name, with ->
        viewer += listOf(name) + with.map {
            if (it is ByteBuffer) { check(it.isDirect); it.bytes() } else it
        }
    })
    val seen = listOf<List<Any?>>(
        listOf("welcome", INFO, RIGHTS, SCREENS),
        listOf("screens", SCREENS),
        listOf("rights", RIGHTS),
        listOf("video", VIDEO),
        listOf("picture", 5L, true, listOf<Byte>(1, 2, 3, -1)),
        listOf("picture", 6L, false, listOf<Byte>()),
        listOf("videoStopped", "the screen went away"),
        listOf("audio", AUDIO),
        listOf("audioPacket", listOf<Byte>(9, 8)),
        listOf("audioStopped", "muted"),
        listOf("stats", STATS),
        listOf("pointer", PointerLook.Help),
        listOf("pointerPicture", 2, 1, 1, 0, 150, listOf<Byte>(1, 2, 3, 4, 5, 6, 7, -1)),
        listOf("ownScreen", NO_SCREEN),
        listOf("ownScreen", 2),
        listOf("darkScreen", true),
        listOf("refused", "not allowed"),
        listOf("ended", EndReason.Version),
    )
    same(seen, viewer)
}

internal fun throwingListeners() {
    var node = 0
    nodeEvents(listener { _, _ -> node++; error("the app is broken") })
    same(12, node, "each event comes although the one before it threw")
    var viewer = 0
    viewerEvents(listener { _, _ -> viewer++; throw OutOfMemoryError("not really") })
    same(18, viewer)
}

internal fun threads() {
    val seen = mutableSetOf<Thread>()
    nodeEvents(listener { _, _ ->
        val thread = Thread.currentThread()
        same("farhand-check", thread.name)
        check(thread.isDaemon) { "a core thread holds up the exit" }
        seen += thread
    })
    same(1, seen.size, "one Java thread for one core thread")
    // It has ended, and the JVM knows.
    seen.first().join(5_000)
    check(!seen.first().isAlive) { "the thread never let go of the JVM" }

    // Many threads leave nothing behind.
    val before = Thread.activeCount()
    repeat(2_000) { nodeEvents(listener { _, _ -> }) }
    check(Thread.activeCount() <= before + 1) { "${Thread.activeCount()} threads, $before before" }
}

private fun usedMemory(): Long {
    repeat(3) { System.gc(); Thread.sleep(50) }
    return Runtime.getRuntime().run { totalMemory() - freeMemory() }
}

/**
 * The JVM says nothing about references that Rust forgets to free, and Android
 * stops the app for them. So this remembers what Rust was given, and asks
 * while the core's thread is still running.
 */
internal class Given {
    private val given = mutableListOf<WeakReference<Any>>()

    fun <T : Any> remember(value: T): T {
        if (given.size < 1_000) given += WeakReference(value)
        return value
    }

    fun checkFreed() {
        usedMemory()
        val kept = given.count { it.get() != null }
        check(kept <= 1) { "Rust still holds $kept of ${given.size}" }
    }
}

private fun residentKb() = java.io.File("/proc/self/status").takeIf { it.exists() }?.readLines()
    ?.first { it.startsWith("VmRSS") }?.filter(Char::isDigit)?.toLong() ?: 0

internal fun manyPictures() {
    val count = 100_000
    val size = 40_000
    var next = 0L
    var sum = 0L
    val buffers = Given()
    val viewer = listener<ViewerEvents> { _, with ->
        same(next++, with[0])
        val data = buffers.remember(with[2] as ByteBuffer)
        same(size, data.remaining())
        val byte = data.get(size - 1).toLong() and 0xFF
        same((next - 1) and 0xFF, byte)
        sum += byte
        if (next == count.toLong()) buffers.checkFreed()
    }
    pumpViewer(viewer, 5_000, size)
    next = 0
    sum = 0
    val (heap, resident) = usedMemory() to residentKb()
    var start = System.nanoTime()
    pumpViewer(viewer, count, size)
    val viewerUs = (System.nanoTime() - start) / 1_000.0 / count
    same(count.toLong(), next)
    same((0L until count).sumOf { it and 0xFF }, sum)

    var made = 0L
    val given = Given()
    val data = ByteBuffer.allocateDirect(size)
    val host = object : HostBackend by unused() {
        override fun openVideo(request: VideoRequest) = object : VideoSource {
            override fun params() = VIDEO
            override fun next(timeoutUs: Long): EncodedPicture {
                data.put(0, made++.toByte())
                val now = System.nanoTime()
                if (made == count.toLong()) given.checkFreed()
                return given.remember(EncodedPicture(data, false, now, now))
            }
            override fun requestKeyFrame() = Unit
            override fun setBitrate(kbps: Int) = Unit
            override fun setPaused(paused: Boolean) = Unit
            override fun close() = Unit
        }
    }
    start = System.nanoTime()
    same((0L until count).sumOf { it and 0xFF }, pumpHost(host, count))
    val hostUs = (System.nanoTime() - start) / 1_000.0 / count
    same(count.toLong(), made)

    val grown = usedMemory() - heap
    val more = residentKb() - resident
    println("        a picture to Kotlin ${"%.1f".format(viewerUs)} µs, from Kotlin " +
        "${"%.1f".format(hostUs)} µs; heap grew ${grown / 1024} KB, process $more KB")
    check(grown < 2_000_000) { "the heap grew by $grown bytes" }
    check(more < 100_000) { "the process grew by $more KB" }
}

private fun unused(): HostBackend = listener { name, _ -> error("$name isn't expected") }
