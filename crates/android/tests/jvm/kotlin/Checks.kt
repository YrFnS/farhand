package com.yrfns.farhand.core

import kotlin.system.exitProcess

/** Runs every check and says which failed. */
fun main() {
    // Loads the library, the way the app does.
    Node.defaultSettings()
    val checks = listOf<Pair<String, () -> Unit>>(
        "values from Rust" to ::valuesFromRust,
        "values there and back" to ::valuesThereAndBack,
        "values that don't fit" to ::valuesThatDontFit,
        "enums" to ::enums,
        "a backend that works" to ::workingBackend,
        "a backend that throws" to ::throwingBackend,
        "events" to ::events,
        "listeners that throw" to ::throwingListeners,
        "threads" to ::threads,
        "100,000 pictures each way" to ::manyPictures,
        "stale handles" to ::staleHandles,
        "closing during calls" to ::closingDuringCalls,
        "closing from a callback" to ::closingFromACallback,
        "panics" to ::panics,
        "QR codes" to ::qrCodes,
    )
    var failed = 0
    for ((name, check) in checks) {
        try {
            check()
            println("ok      $name")
        } catch (error: Throwable) {
            failed++
            println("FAILED  $name")
            error.printStackTrace(System.out)
        }
    }
    println("${checks.size - failed} of ${checks.size} checks passed")
    exitProcess(if (failed == 0) 0 else 1)
}

internal fun <T> same(expected: T, found: T, what: Any = "") {
    if (expected != found) throw AssertionError("$what\n  expected $expected\n  found    $found")
}

internal inline fun <reified T : Throwable> throws(part: String, call: () -> Unit) {
    val thrown = try {
        call()
        null
    } catch (error: Throwable) {
        error
    }
    if (thrown !is T || part !in thrown.message.orEmpty()) {
        throw AssertionError("expected ${T::class.java.simpleName} with '$part'", thrown)
    }
}
