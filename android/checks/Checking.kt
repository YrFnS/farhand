package com.yrfns.farhand.checks.viewer

import kotlin.system.exitProcess

// Just enough to run checks without a test library.

private var passed = 0
private val failures = mutableListOf<String>()

fun check(name: String, body: () -> Unit) {
    try {
        body()
        passed++
    } catch (e: Throwable) {
        failures += "$name: ${e.message ?: e}"
    }
}

fun <T> same(expected: T, actual: T, what: String = "") {
    if (expected != actual) throw AssertionError("$what expected $expected but was $actual".trim())
}

fun near(expected: Float, actual: Float, slack: Float = 0.01f, what: String = "") {
    if (kotlin.math.abs(expected - actual) > slack) throw AssertionError("$what expected $expected but was $actual".trim())
}

fun holds(condition: Boolean, what: String) {
    if (!condition) throw AssertionError(what)
}

fun finish() {
    failures.forEach { println("FAILED $it") }
    println("$passed passed, ${failures.size} failed")
    if (failures.isNotEmpty()) exitProcess(1)
}
