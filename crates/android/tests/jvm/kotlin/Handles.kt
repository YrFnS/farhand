package com.yrfns.farhand.core

import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Method
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread

private val natives: List<Method> =
    Class.forName("com.yrfns.farhand.core.Native").declaredMethods.filter {
        java.lang.reflect.Modifier.isNative(it.modifiers)
    }

/** Something harmless for each parameter. */
private fun harmless(type: Class<*>): Any = when (type) {
    Int::class.java -> 0
    Long::class.java -> 0L
    Float::class.java -> 0f
    Boolean::class.java -> false
    String::class.java -> DEVICE
    Array<String>::class.java -> arrayOf("/nowhere")
    Rights::class.java -> RIGHTS
    Settings::class.java -> SETTINGS
    VideoRequest::class.java -> VideoRequest(0, emptyList(), 0, 0, 0, 0)
    ClipboardContent::class.java -> ClipboardContent("x", null, null)
    ViewerEvents::class.java -> listener<ViewerEvents> { _, _ -> }
    else -> error("no $type at hand")
}

/** Every function that takes a handle refuses one that isn't open. */
internal fun staleHandles() {
    val closed = openThing().also(::closeThing)
    val taking = natives.filter { it.parameterTypes.firstOrNull() == Long::class.java }
    same(25 + 22 + 3 + 1, taking.size, "functions with a handle")
    for (method in taking) {
        for (handle in listOf(0L, -1L, 123_456_789L, Long.MAX_VALUE, Long.MIN_VALUE, closed)) {
            val with = method.parameterTypes.map(::harmless).toTypedArray()
            with[0] = handle
            val thrown = try {
                method.invoke(null, *with)
                null
            } catch (error: InvocationTargetException) {
                error.targetException
            }
            val quiet = method.name == "clipboardChanged" ||
                (method.name in listOf("nodeClose", "viewerClose", "browserClose") && handle == closed)
            val expected = when {
                quiet -> null
                method.name.startsWith("node") -> "farhand isn't running"
                else -> "the session has ended"
            }
            same(expected, thrown?.message, "${method.name} with $handle")
            check(thrown == null || thrown is CoreException) { "${method.name} threw $thrown" }
        }
    }
    closeThing(closed)
    throws<CoreException>("closed") { useThing(closed, 0) }
    throws<CoreException>("never") { closeThing(closed + 1_000_000) }
    same(0L, livingThings())
}

internal fun closingDuringCalls() {
    val used = AtomicLong()
    val refused = AtomicLong()
    repeat(300) {
        val thing = openThing()
        val begun = AtomicInteger()
        val users = List(4) {
            thread {
                try {
                    while (true) {
                        begun.incrementAndGet()
                        // Rust asserts that it isn't gone halfway.
                        useThing(thing, 20)
                        used.incrementAndGet()
                    }
                } catch (error: CoreException) {
                    same("that thing is closed", error.message)
                    refused.incrementAndGet()
                }
            }
        }
        while (begun.get() < 4) Thread.onSpinWait()
        List(2) { thread { closeThing(thing) } }.forEach(Thread::join)
        users.forEach(Thread::join)
    }
    same(1_200L, refused.get())
    check(used.get() > 300) { "only ${used.get()} calls got through" }
    same(0L, livingThings(), "things that nobody holds")
}

/** Ending waits for the very thread that asks for it here. */
internal fun closingFromACallback() {
    repeat(50) {
        val closed = AtomicInteger()
        openCaller(listener { _, with ->
            closeThing(with[0] as Long)
            closed.incrementAndGet()
        })
        val end = System.nanoTime() + 5_000_000_000
        while (livingThings() > 0) {
            check(System.nanoTime() < end) { "it waits for itself" }
            Thread.sleep(1)
        }
        check(closed.get() > 0)
    }
}

internal fun panics() {
    repeat(2) {
        try {
            panic()
            error("it went on")
        } catch (error: CoreException) {
            same("farhand's core ran into a mistake of its own", error.message)
        }
    }
}
