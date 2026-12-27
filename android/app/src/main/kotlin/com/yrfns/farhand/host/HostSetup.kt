package com.yrfns.farhand.host

import android.Manifest
import android.app.AppOpsManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Process
import android.provider.Settings
import com.yrfns.farhand.R

/**
 * One thing the owner can switch on. Show `title` and `why`. Then, for a
 * [permission], call `Activity.requestPermissions`, or start [intent] when
 * there is none or Android no longer asks. With neither, only the setup
 * script can do it: see `android/scripts/farhand-setup.sh`.
 */
class HostStep internal constructor(
    val kind: Kind,
    /** String resources. */
    val title: Int,
    val why: Int,
    /** Without it the phone can't be controlled at all. */
    val needed: Boolean,
    val permission: String? = null,
    val intent: Intent? = null,
) {
    enum class Kind { Notifications, LocalNetwork, Touch, Sound, NoQuestions, Helper }

    /** Only the setup from a computer can do it, and the phone can be controlled without it. */
    val full: Boolean get() = kind == Kind.NoQuestions || kind == Kind.Helper
}

/** What is still missing for this phone to be controlled, the most important first. */
object HostSetup {
    /** `Manifest.permission.ACCESS_LOCAL_NETWORK`, which came with Android 17. */
    internal const val ACCESS_LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val ANDROID_17 = 37

    /** `AppOpsManager.OPSTR_PROJECT_MEDIA`, which Android's own list leaves out. */
    private const val PROJECT_MEDIA = "android:project_media"

    fun missing(context: Context, status: HostStatus): List<HostStep> = buildList {
        val app = Uri.fromParts("package", context.packageName, null)
        val appPage = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, app)
        if (!status.canShowNotice) {
            val page = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            add(
                HostStep(
                    HostStep.Kind.Notifications, R.string.host_step_notice, R.string.host_step_notice_why, true,
                    Manifest.permission.POST_NOTIFICATIONS.takeUnless { has(context, it) }, page,
                ),
            )
        }
        if (Build.VERSION.SDK_INT >= ANDROID_17 && !has(context, ACCESS_LOCAL_NETWORK)) {
            add(
                HostStep(
                    HostStep.Kind.LocalNetwork, R.string.host_step_network, R.string.host_step_network_why, true,
                    ACCESS_LOCAL_NETWORK, appPage,
                ),
            )
        }
        // The helper touches as well, but it ends when the phone restarts.
        if (TouchService.running == null) {
            add(
                HostStep(
                    HostStep.Kind.Touch, R.string.host_step_touch, R.string.host_step_touch_why,
                    status.touch == Way.None, intent = Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS),
                ),
            )
        }
        if (!PhoneSound.allowed(context)) {
            add(
                HostStep(
                    HostStep.Kind.Sound, R.string.host_step_sound, R.string.host_step_sound_why, false,
                    Manifest.permission.RECORD_AUDIO, appPage,
                ),
            )
        }
        if (!captureAllowed(context)) {
            add(HostStep(HostStep.Kind.NoQuestions, R.string.host_step_ask, R.string.host_step_ask_why, false))
        }
        if (status.screen != Way.Helper) {
            add(HostStep(HostStep.Kind.Helper, R.string.host_step_helper, R.string.host_step_helper_why, false))
        }
    }

    /** True once the setup script has run: sharing the screen then asks nobody. */
    internal fun captureAllowed(context: Context): Boolean =
        context.getSystemService(AppOpsManager::class.java)
            .unsafeCheckOpNoThrow(PROJECT_MEDIA, Process.myUid(), context.packageName) == AppOpsManager.MODE_ALLOWED

    private fun has(context: Context, permission: String): Boolean =
        context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
}
