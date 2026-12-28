package com.yrfns.farhand.checks.dark

import com.yrfns.farhand.checks.host.Phone
import com.yrfns.farhand.checks.host.check
import com.yrfns.farhand.checks.host.refuses
import com.yrfns.farhand.checks.host.same
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.helper.Channel
import com.yrfns.farhand.helper.DarkGuard
import com.yrfns.farhand.helper.DarkServer
import com.yrfns.farhand.helper.HelperDark
import com.yrfns.farhand.helper.Wire
import java.io.File
import java.io.PipedInputStream
import java.io.PipedOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

// The dark screen: the guard with a made-up phone, then the app and the helper over a real
// connection with a real program as the guard, which a crash can end.

fun main(args: Array<String>) {
    if (args.isNotEmpty()) return guard(File(args[0]))
    alone()
    together()
}

private const val WAIT = 5L

/** What the phone does is written down, and it sleeps when it is locked. */
private class Body(val done: (String) -> Unit, val locks: Boolean = true) {
    @Volatile var on = true
    @Volatile var lit = true
    fun guard() = DarkGuard(::power, { on }, {
        done("lock")
        if (!locks) throw IllegalStateException("not allowed")
        on = false
    })

    /** The same again is nothing to a display. */
    private fun power(now: Boolean) {
        if (lit != now) done(if (now) "lit" else "dark")
        lit = now
    }
}

private class Held(locks: Boolean = true) {
    val done = LinkedBlockingQueue<String>()
    val said = LinkedBlockingQueue<String>()
    val body = Body(done::add, locks)
    val orders = PipedOutputStream()
    private val ended = CompletableFuture<Throwable?>()

    init {
        val input = PipedInputStream(orders)
        Thread { ended.complete(runCatching { body.guard().hold(input, said::add) }.exceptionOrNull()) }.start()
        same(said.poll(WAIT, TimeUnit.SECONDS), DarkGuard.DARK)
        same(done.poll(WAIT, TimeUnit.SECONDS), "dark")
    }

    fun end(): List<String> {
        ended.get(WAIT, TimeUnit.SECONDS)
        return done.toList()
    }
}

private fun alone() {
    check("dark: lit on a wish, and nothing is locked") {
        val held = Held()
        held.orders.write("light\n".toByteArray())
        held.orders.flush()
        same(held.end(), listOf("lit"))
    }
    check("dark: without anyone to serve the phone is locked, and sleeps") {
        val held = Held()
        held.orders.close()
        same(held.end(), listOf("lock"))
    }
    check("dark: a phone that doesn't lock is lit all the same") {
        val held = Held(locks = false)
        held.orders.close()
        same(held.end(), listOf("lock", "lit"))
    }
    check("dark: the power button ends it") {
        val held = Held()
        held.body.on = false
        same(held.said.poll(WAIT, TimeUnit.SECONDS), DarkGuard.BUTTON)
        same(held.end(), emptyList<String>())
    }
    check("dark: a display that Android lights gets dark again") {
        val held = Held()
        held.body.lit = true
        same(held.done.poll(WAIT, TimeUnit.SECONDS), "dark")
        held.orders.close()
        same(held.end(), listOf("lock"))
    }
    check("dark: a display that refuses leaves none dark") {
        val done = mutableListOf<Boolean>()
        val guard = DarkGuard({ done += it; if (!it) error("no") }, { true }, {})
        refuses<IllegalStateException> { guard.hold("".byteInputStream()) {} }
        same(done, listOf(false, true))
    }
}

/** The guard as a program. What it does to the phone is a line in [log]. */
private fun guard(log: File) {
    val body = Body({ log.appendText("$it\n") })
    if (File("$log.asleep").exists()) body.on = false
    if (File("$log.refuses").exists()) return println("No way to do it here.")
    // As a phone's own parts may.
    if (File("$log.talks").exists()) println("no app info: something")
    body.guard().hold(System.`in`, ::println)
}

private class Desk : AutoCloseable {
    val log: File = File.createTempFile("farhand-dark", ".log")
    val rescued = LinkedBlockingQueue<String>()
    var guard: Process? = null
    @Volatile private var helper: Wire? = null
    private val phone = Phone { channel, wire ->
        same(channel, Channel.Dark)
        helper = wire
        DarkServer(::start) { rescued += "rescued" }.serve(wire)
    }

    private fun start(): Process {
        val java = File(System.getProperty("java.home"), "bin/java").path
        val name = "com.yrfns.farhand.checks.dark.DarkChecksKt"
        return ProcessBuilder(java, "-cp", System.getProperty("java.class.path"), name, log.path)
            .start().also { guard = it }
    }

    fun wire() = phone.dial(Channel.Dark)
    val locked = LinkedBlockingQueue<String>()
    fun open() = HelperDark.over(wire()) { locked.add("locked") }
    fun done(): List<String> {
        val guard = checkNotNull(guard)
        CompletableFuture.supplyAsync(guard::waitFor).get(WAIT, TimeUnit.SECONDS)
        return log.readLines()
    }

    /** The helper is gone, and the guard with it. */
    fun crash() = checkNotNull(helper).close()

    override fun close() {
        guard?.destroy()
        phone.close()
        log.delete()
    }
}

private fun HelperDark.news() = CompletableFuture<String>().also { news ->
    Thread { news.complete(hold() ?: "as wanted") }.start()
}

private fun CompletableFuture<String>.now(): String = get(WAIT, TimeUnit.SECONDS)

private fun together() {
    check("dark: the app's wishes reach the phone, and are done when they return") {
        Desk().use { desk ->
            val dark = desk.open()
            val news = dark.news()
            dark.light()
            same(desk.log.readLines(), listOf("dark", "lit"))
            dark.close()
            same(news.now(), "as wanted")
        }
        Desk().use { desk ->
            val dark = desk.open()
            val news = dark.news()
            dark.close()
            same(desk.log.readLines(), listOf("dark", "lock"))
            same(news.now(), "as wanted")
            same(desk.rescued.size, 0)
        }
    }
    check("dark: an app that is gone leaves the phone locked") {
        Desk().use { desk ->
            val wire = desk.wire()
            HelperDark.over(wire) { false }
            // As the system does for one that crashed.
            wire.close()
            same(desk.done(), listOf("dark", "lock"))
        }
    }
    check("dark: a guard that is ended by force is made up for, and the app hears of it") {
        Desk().use { desk ->
            val dark = desk.open()
            val news = dark.news()
            checkNotNull(desk.guard).destroy()
            same(desk.rescued.poll(WAIT, TimeUnit.SECONDS), "rescued")
            check("locked" in news.now())
            dark.close()
        }
    }
    check("dark: without the helper the app locks the phone itself") {
        Desk().use { desk ->
            val news = desk.open().news()
            desk.crash()
            check("locked" in news.now())
            same(desk.locked.size, 1)
        }
    }
    check("dark: a guard that wasn't understood leaves no dark phone behind") {
        Desk().use { desk ->
            val mark = File("${desk.log}.talks").apply { createNewFile() }
            refuses<BackendException> { desk.open() }
            same(desk.done(), listOf("dark", "lock"))
            mark.delete()
        }
    }
    check("dark: a phone that can't says why") {
        Desk().use { desk ->
            val mark = File("${desk.log}.refuses").apply { createNewFile() }
            val why = refuses<BackendException> { desk.open() }
            same(why.message, "No way to do it here.")
            mark.delete()
        }
    }
}
