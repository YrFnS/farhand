package com.yrfns.farhand.host

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.yrfns.farhand.helper.HelperReturn

/**
 * Implemented by the app's Application class: starts the node, if it isn't
 * running, with whatever service keeps it running. Android 15 refuses a
 * service of the kinds camera, dataSync, mediaPlayback, mediaProjection,
 * microphone and phoneCall here. The screen needs none of them: it is asked
 * for when a session wants it.
 */
interface HostStarter {
    fun startHost()
}

/** Starting when the phone starts, and after an update. */
object HostStart {
    private const val AT_BOOT = "startAtBoot"

    /** Off until the owner turns it on. */
    fun atBoot(context: Context): Boolean = prefs(context).getBoolean(AT_BOOT, false)

    fun setAtBoot(context: Context, on: Boolean) = prefs(context).edit().putBoolean(AT_BOOT, on).apply()

    /**
     * Android says that the phone has started, or it has started the
     * accessibility service, which it also does when farhand was killed.
     */
    internal fun phoneIsUp(context: Context) {
        if (atBoot(context)) (context.applicationContext as? HostStarter)?.startHost()
        HelperReturn.of(context).phoneIsUp()
    }

    internal fun prefs(context: Context) = context.getSharedPreferences("host", Context.MODE_PRIVATE)
}

class HostBootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        // An update ends the app, and Android starts nothing of it again by itself.
        if (intent.action in STARTS) HostStart.phoneIsUp(context)
    }

    private companion object {
        val STARTS = setOf(Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED)
    }
}
