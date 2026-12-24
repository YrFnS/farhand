package com.yrfns.farhand.files

import java.io.IOException

/**
 * Does [work] on a file, and [undo]es it when anything goes wrong. Android's storage throws more
 * than [IOException], and an exception nobody catches stops the app. Here every one becomes that.
 */
fun <T> moving(undo: () -> Unit = {}, work: () -> T): T = try {
    work()
} catch (e: Exception) {
    try {
        undo()
    } catch (also: Exception) {
        e.addSuppressed(also)
    }
    throw e as? IOException ?: IOException("Android refused: ${e.message ?: e.javaClass.simpleName}", e)
}
