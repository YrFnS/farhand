package com.yrfns.farhand.node

import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.os.Build

/** From Android 17 on, an app has to ask before it may find or reach devices on the same network. */
object LocalNetwork {
    /** `Manifest.permission.ACCESS_LOCAL_NETWORK`. */
    const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val ANDROID_17 = 37

    fun missing(context: Context): Boolean =
        Build.VERSION.SDK_INT >= ANDROID_17 && context.checkSelfPermission(PERMISSION) != PERMISSION_GRANTED
}
