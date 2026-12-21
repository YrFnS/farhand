package com.yrfns.phase0

import android.os.SystemClock
import android.view.InputDevice
import android.view.InputEvent
import android.view.MotionEvent
import java.io.DataInputStream
import java.io.IOException
import java.lang.reflect.Method
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import kotlin.system.exitProcess

/**
 * Started over ADB, outside the app, with ADB's rights: it may touch the screen as a finger does.
 * It listens inside the phone only and takes touches only from whoever knows the token.
 */
object Helper {
    const val PORT = 47801
    const val TOKEN_LENGTH = 32
    const val DOWN = 0
    const val UP = 1
    const val MOVE = 2

    /** `InputManager.INJECT_INPUT_EVENT_MODE_ASYNC` */
    private const val WITHOUT_WAITING = 0

    @JvmStatic
    fun main(args: Array<String>) {
        val token = args.singleOrNull()?.takeIf { it.length == TOKEN_LENGTH }
        if (token == null) {
            System.err.println("the helper needs the token that the setup script makes")
            exitProcess(1)
        }
        val touch = Injector()
        ServerSocket(PORT, 1, InetAddress.getLoopbackAddress()).use { server ->
            println("helper ready")
            while (true) {
                try {
                    server.accept().use { serve(it, token, touch) }
                } catch (e: IOException) {
                    // The app closed the connection, as it does after each run.
                    println("helper waiting (${e.message ?: "connection closed"})")
                }
            }
        }
    }

    private fun serve(socket: Socket, token: String, touch: Injector) {
        val input = DataInputStream(socket.getInputStream())
        val said = ByteArray(TOKEN_LENGTH).also(input::readFully)
        if (!said.contentEquals(token.toByteArray())) throw IOException("wrong token")
        while (true) touch.send(input.readInt(), input.readFloat(), input.readFloat())
    }

    /** Hidden Android API, reached by name: it moved from one class to another in Android 14. */
    private class Injector {
        private val manager: Any
        private val inject: Method
        private var downAt = 0L

        init {
            val type = try {
                Class.forName("android.hardware.input.InputManagerGlobal")
            } catch (_: ClassNotFoundException) {
                Class.forName("android.hardware.input.InputManager")
            }
            manager = checkNotNull(type.getDeclaredMethod("getInstance").invoke(null))
            inject = type.getMethod("injectInputEvent", InputEvent::class.java, Int::class.javaPrimitiveType)
        }

        fun send(action: Int, x: Float, y: Float) {
            val now = SystemClock.uptimeMillis()
            if (action == DOWN) downAt = now
            val event = MotionEvent.obtain(downAt, now, action, x, y, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            if (inject.invoke(manager, event, WITHOUT_WAITING) != true) println("Android refused a touch")
            event.recycle()
        }
    }
}
