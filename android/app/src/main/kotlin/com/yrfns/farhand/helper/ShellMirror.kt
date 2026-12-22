/*
 * Follows scrcpy's ScreenCapture, DisplayManager and SurfaceControl:
 * Copyright (C) 2018 Genymobile
 * Copyright (C) 2018-2026 Romain Vimont
 * Licensed under the Apache License, Version 2.0. See NOTICE.
 * Changed: rewritten in Kotlin, and cut down to the main screen on Android 13 and newer.
 */
package com.yrfns.farhand.helper

import android.graphics.Rect
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.os.IBinder
import android.view.Surface
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.host.Geometry
import com.yrfns.farhand.host.Mirror
import com.yrfns.farhand.host.Size
import java.lang.reflect.InvocationTargetException

/** The main screen, as ADB's rights show it: nobody is asked, and the lock screen is no end. */
internal class ShellMirror : Mirror {
    private var display: VirtualDisplay? = null

    /** For Android 13, where the way above doesn't exist yet. */
    private var token: IBinder? = null

    override fun geometry(): Geometry = ShellScreen.geometry()

    override fun show(surface: Surface, size: Size, dpi: Int) {
        close()
        try {
            display = DisplayManager::class.java.getMethod(
                "createVirtualDisplay",
                String::class.java,
                Int::class.java,
                Int::class.java,
                Int::class.java,
                Surface::class.java,
            ).invoke(null, "farhand", size.width, size.height, MAIN_SCREEN, surface) as VirtualDisplay
        } catch (e: ReflectiveOperationException) {
            try {
                token = SurfaceDisplay.show(surface, size)
            } catch (older: ReflectiveOperationException) {
                // Another encoder wouldn't change it. The app goes on with Android's own sharing.
                throw BackendException(
                    BackendException.Kind.Unsupported,
                    "The helper can't show this phone's screen (${why(e)}; ${why(older)}).",
                )
            }
        }
    }

    private fun why(e: ReflectiveOperationException): String {
        val cause = (e as? InvocationTargetException)?.targetException ?: e
        return "${cause.javaClass.simpleName}: ${cause.message}"
    }

    /** Nothing ends this but the helper itself. */
    override fun check() = Unit

    override fun close() {
        display?.release()
        display = null
        token?.let(SurfaceDisplay::end)
        token = null
    }

    companion object {
        const val MAIN_SCREEN = 0
    }
}

internal object ShellScreen {
    private val manager: Any = checkNotNull(
        Class.forName("android.hardware.display.DisplayManagerGlobal").getDeclaredMethod("getInstance").invoke(null),
    )
    private val info = manager.javaClass.getMethod("getDisplayInfo", Int::class.java)

    fun geometry(): Geometry {
        val now = read()
        return Geometry(Size(now.int("logicalWidth"), now.int("logicalHeight")), now.int("logicalDensityDpi"))
    }

    fun layerStack(): Int = read().int("layerStack")

    private fun read(): Any =
        checkNotNull(info.invoke(manager, ShellMirror.MAIN_SCREEN)) { "Android doesn't describe its screen" }

    private fun Any.int(name: String): Int = javaClass.getDeclaredField(name).getInt(this)
}

/** `android.view.SurfaceControl` as it was up to Android 13. */
private object SurfaceDisplay {
    private val type = Class.forName("android.view.SurfaceControl")

    fun show(surface: Surface, size: Size): IBinder {
        // Since Android 12 ADB may not ask for a display that shows protected windows.
        val token = type.getMethod("createDisplay", String::class.java, Boolean::class.java)
            .invoke(null, "farhand", false) as IBinder
        val screen = ShellScreen.geometry().size
        type.getMethod("openTransaction").invoke(null)
        try {
            type.getMethod("setDisplaySurface", IBinder::class.java, Surface::class.java).invoke(null, token, surface)
            type.getMethod(
                "setDisplayProjection",
                IBinder::class.java,
                Int::class.java,
                Rect::class.java,
                Rect::class.java,
            ).invoke(null, token, 0, Rect(0, 0, screen.width, screen.height), Rect(0, 0, size.width, size.height))
            type.getMethod("setDisplayLayerStack", IBinder::class.java, Int::class.java)
                .invoke(null, token, ShellScreen.layerStack())
        } finally {
            type.getMethod("closeTransaction").invoke(null)
        }
        return token
    }

    fun end(token: IBinder) {
        type.getMethod("destroyDisplay", IBinder::class.java).invoke(null, token)
    }
}
