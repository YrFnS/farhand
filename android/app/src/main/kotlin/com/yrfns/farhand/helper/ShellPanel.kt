/*
 * Follows scrcpy's Device, SurfaceControl and DisplayControl:
 * Copyright (C) 2018 Genymobile
 * Copyright (C) 2018-2026 Romain Vimont
 * Licensed under the Apache License, Version 2.0. See NOTICE.
 * Changed: rewritten in Kotlin, and cut down to Android 13 and newer.
 */
package com.yrfns.farhand.helper

import android.annotation.SuppressLint
import android.os.Build
import android.os.IBinder
import android.system.Os

/**
 * The phone's own displays, switched off and on below Android. It takes the phone for awake
 * meanwhile, so the mirror and touches go on. Android itself lights them when the phone wakes.
 */
@SuppressLint("PrivateApi", "BlockedPrivateApi", "DiscouragedPrivateApi")
internal object ShellPanel {
    private const val OFF = 0
    private const val NORMAL = 2
    private val control = Class.forName("android.view.SurfaceControl")

    /** Where the displays are listed. Android 14 moved that into its system server. */
    private val lists: Class<*> by lazy {
        if (control.methods.any { it.name == "getPhysicalDisplayIds" }) control else fromTheServer()
    }

    fun power(on: Boolean) {
        val set = control.getMethod("setDisplayPowerMode", IBinder::class.java, Int::class.java)
        for (display in displays()) set.invoke(null, display, if (on) NORMAL else OFF)
    }

    private fun displays(): List<IBinder> {
        // Honor's Android 14 lists displays that it then doesn't switch.
        val honor = Build.VERSION.SDK_INT >= 34 && Build.BRAND.equals("honor", ignoreCase = true)
        val only = if (honor) control.methods.find { it.name == "getInternalDisplayToken" } else null
        if (only != null) return listOf(only.invoke(null) as IBinder)
        val ids = lists.getMethod("getPhysicalDisplayIds").invoke(null) as LongArray
        val token = lists.getMethod("getPhysicalDisplayToken", Long::class.java)
        return ids.map { checkNotNull(token.invoke(null, it)) { "Android has no display $it" } as IBinder }
            .ifEmpty { error("Android lists no display") }
    }

    private fun fromTheServer(): Class<*> {
        val factory = Class.forName("com.android.internal.os.ClassLoaderFactory").getDeclaredMethod(
            "createClassLoader", String::class.java, String::class.java, String::class.java, ClassLoader::class.java,
            Int::class.java, Boolean::class.java, String::class.java,
        )
        val server = factory.invoke(
            null, Os.getenv("SYSTEMSERVERCLASSPATH"), null, null, ClassLoader.getSystemClassLoader(), 0, true, null,
        ) as ClassLoader
        val found = server.loadClass("com.android.server.display.DisplayControl")
        Runtime::class.java.getDeclaredMethod("loadLibrary0", Class::class.java, String::class.java)
            .apply { isAccessible = true }.invoke(Runtime.getRuntime(), found, "android_servers")
        return found
    }
}
