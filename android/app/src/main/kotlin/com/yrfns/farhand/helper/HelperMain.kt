package com.yrfns.farhand.helper

import android.annotation.SuppressLint
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Looper
import android.os.Process
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.ScreenEncoder
import com.yrfns.farhand.host.SoundEncoder
import java.io.File
import kotlin.system.exitProcess

/**
 * The helper: a program that the setup script starts over ADB, outside the
 * app, with ADB's rights. It touches the screen as a finger does and sees it
 * without asking, for the app and nobody else. It ends when the app is
 * removed or updated, when the app asks it to, and when the phone restarts.
 */
object HelperMain {
    private const val APP_CHECK_MILLIS = 10_000L

    /** The app's package, its user number, and where its file is. */
    @JvmStatic
    fun main(args: Array<String>) {
        val uid = args.getOrNull(1)?.toIntOrNull()
        if (args.size != 3 || uid == null || uid < Process.FIRST_APPLICATION_UID) {
            System.err.println("the helper is started by farhand-setup.sh")
            exitProcess(1)
        }
        Looper.prepareMainLooper()
        ShellContext.prepare()
        HostReport.echo = ::println
        val clipboard = ShellClipboard()
        val token = Handshake.newToken()
        val server = HelperServer(token, uid, ::println) { channel, wire ->
            when (channel) {
                Channel.Main -> clipboard.serve(wire) {
                    println("helper stopped by the app")
                    exitProcess(0)
                }
                Channel.Input -> ShellHand(clipboard).serve(wire)
                Channel.Video -> {
                    // Some phones' encoders hang on a thread without one.
                    Looper.prepare()
                    MediaServer.video(wire) {
                        ShellHand.wake()
                        ScreenEncoder(it, ShellMirror())
                    }
                }
                Channel.Dark -> DarkServer({ DarkMain.start(File(args[2])) }) { DarkGuard.ofThisPhone().end() }.serve(wire)
                Channel.Audio -> MediaServer.audio(wire) { SoundEncoder(record()) }
            }
        }
        Thread({
            server.run()
            exitProcess(1)
        }, "farhand-listen").start()
        Thread({ endWith(File(args[2])) }, "farhand-app").apply { isDaemon = true }.start()
        announce(args[0], uid, server.port, token)
        println("helper ready")
        Looper.loop()
    }

    /** An updated app has another file, and another helper. */
    private fun endWith(app: File) {
        while (app.exists()) Thread.sleep(APP_CHECK_MILLIS)
        println("helper stopped: farhand was removed or updated")
        exitProcess(0)
    }

    /** Tells the app, and only it, where the helper listens and what the token is. */
    private fun announce(app: String, uid: Int, port: Int, token: ByteArray) {
        val command = ProcessBuilder(
            "am", "broadcast", "--user", (uid / USER_RANGE).toString(), "--include-stopped-packages",
            "-n", "$app/${HelperReceiver::class.java.name}",
            "--ei", HelperReceiver.EXTRA_PORT, port.toString(),
            "--es", HelperReceiver.EXTRA_TOKEN, token.toHex(),
        ).redirectErrorStream(true).start()
        command.inputStream.readBytes()
        if (command.waitFor() == 0) return
        System.err.println("could not tell the app about the helper")
        exitProcess(1)
    }

    /** `UserHandle.PER_USER_RANGE` */
    private const val USER_RANGE = 100_000

    /** All that the phone plays. Android plays it here instead of on the phone meanwhile. */
    // ADB's shell holds the rights for this source, which lint only knows for ordinary apps.
    @SuppressLint("MissingPermission", "WrongConstant")
    private fun record(): AudioRecord = AudioRecord.Builder()
        .setContext(ShellContext)
        .setAudioSource(MediaRecorder.AudioSource.REMOTE_SUBMIX)
        .setAudioFormat(SoundEncoder.FORMAT)
        .setBufferSizeInBytes(SoundEncoder.bufferBytes())
        .build()
}
