package com.yrfns.farhand.host

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.Settings

/** Android's switch that lets farhand read the phone's files. Only for a device that may look through them. */
object AllFiles {
    fun allowed(): Boolean = Environment.isExternalStorageManager()

    /** Opens Android's screen with the switch. False where there is none. */
    fun ask(context: Context): Boolean {
        val app = Uri.fromParts("package", context.packageName, null)
        return listOf(
            Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, app),
            // Some makers have only the list of all apps.
            Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION),
        ).any { page ->
            try {
                context.startActivity(page)
                true
            } catch (_: ActivityNotFoundException) {
                false
            }
        }
    }
}
