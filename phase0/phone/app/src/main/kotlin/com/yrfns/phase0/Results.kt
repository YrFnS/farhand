package com.yrfns.phase0

import android.content.Context
import android.util.Log
import java.io.File
import java.time.LocalTime
import java.time.temporal.ChronoUnit

/** What the tests found, kept in one text file that survives a reboot. */
object Results {
    private const val TAG = "phase0"

    private fun file(context: Context) = File(context.filesDir, "results.txt")

    @Synchronized
    fun add(context: Context, line: String) {
        Log.i(TAG, line)
        val file = file(context)
        // Every result depends on the phone it came from.
        if (!file.exists()) file.writeText("${Phone.name()}\n")
        file.appendText("${LocalTime.now().truncatedTo(ChronoUnit.SECONDS)}  $line\n")
    }

    @Synchronized
    fun read(context: Context): String = file(context).takeIf(File::exists)?.readText().orEmpty()

    @Synchronized
    fun clear(context: Context) {
        file(context).delete()
    }
}
