package com.yrfns.farhand.helper

import android.os.Looper
import android.system.ErrnoException
import android.system.Os
import java.io.File
import java.io.FileDescriptor
import java.io.FileOutputStream
import java.io.PrintStream
import kotlin.system.exitProcess

/** The program around [DarkGuard], which the helper starts. */
object DarkMain {
    @JvmStatic
    fun main(@Suppress("unused") args: Array<String>) {
        // The helper reads this, and all else that is said on some phones would be taken for an answer.
        val says = PrintStream(FileOutputStream(FileDescriptor.out))
        System.setOut(System.err)
        try {
            // It has to outlive the helper, also when all of its session is ended.
            Os.setsid()
        } catch (_: ErrnoException) {
            // It has one already.
        }
        val done = try {
            Looper.prepareMainLooper()
            ShellContext.prepare()
            // Without that right it could never lock the phone again.
            ShellHand.mayTouch()
            DarkGuard.ofThisPhone().hold(System.`in`, says::println)
            0
        } catch (e: Throwable) {
            says.println(whyNot(e))
            1
        }
        exitProcess(done)
    }

    /** `apk` is the app's own file, as the setup script gives it to the helper. */
    internal fun start(apk: File): Process =
        // Nobody reads its errors, and a full pipe would stop it.
        ProcessBuilder("sh", "-c", "exec app_process / ${DarkMain::class.java.name} 2>/dev/null")
            .apply { environment()["CLASSPATH"] = apk.path }
            .start()
}
