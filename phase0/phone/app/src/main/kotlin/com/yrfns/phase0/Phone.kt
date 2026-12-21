package com.yrfns.phase0

import android.app.AppOpsManager
import android.content.Context
import android.os.Build
import android.os.Process
import android.provider.Settings

/** Facts about this phone that the tests depend on. */
object Phone {
    /** `AppOpsManager.OPSTR_PROJECT_MEDIA`, which the SDK hides. */
    private const val PROJECT_MEDIA = "android:project_media"

    fun name() = "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), " +
        "patch ${Build.VERSION.SECURITY_PATCH}, build ${Build.DISPLAY}"

    /** True once the setup script has run: capture should then need no prompt. */
    fun captureAllowed(context: Context): Boolean =
        context.getSystemService(AppOpsManager::class.java)
            .unsafeCheckOpNoThrow(PROJECT_MEDIA, Process.myUid(), context.packageName) == AppOpsManager.MODE_ALLOWED

    /** Goes up by one at each start of the phone. */
    fun bootCount(context: Context): Int = Settings.Global.getInt(context.contentResolver, Settings.Global.BOOT_COUNT, 0)
}

/** The few values the app remembers. */
class Memory(context: Context) {
    private val prefs = context.getSharedPreferences("phase0", Context.MODE_PRIVATE)

    /** The boot in which the capture test last ran, or -1 when it never did. */
    var captureBoot: Int
        get() = prefs.getInt("captureBoot", -1)
        set(value) = prefs.edit().putInt("captureBoot", value).apply()

    var helperToken: String
        get() = prefs.getString("helperToken", null).orEmpty()
        set(value) = prefs.edit().putString("helperToken", value).apply()

    var pc: String
        get() = prefs.getString("pc", null).orEmpty()
        set(value) = prefs.edit().putString("pc", value).apply()
}
