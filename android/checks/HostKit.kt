package com.yrfns.farhand.checks.host

// What the checks of this folder share.

private var passed = 0

internal fun check(what: String, work: () -> Unit) {
    try {
        work()
    } catch (e: Throwable) {
        println("FAILED: $what")
        throw e
    }
    passed++
    println("ok: $what")
}

internal fun same(got: Any?, wanted: Any?) = check(got == wanted) { "wanted $wanted, got $got" }

internal inline fun <reified T : Throwable> refuses(work: () -> Unit): T {
    try {
        work()
    } catch (e: Throwable) {
        check(e is T) { "wanted ${T::class.java.simpleName}, got $e" }
        return e
    }
    error("nothing refused it")
}
