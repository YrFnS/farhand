package com.yrfns.farhand.host

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.yrfns.farhand.R

/**
 * Tells the phone's owner that it is being controlled, with a way to stop it.
 * The app calls [show] when a session starts and [hide] when the last one
 * ended. [PhoneBackend] shows it too for as long as anything is in use, so a
 * forgotten call never leaves the phone controlled in silence.
 */
object HostNotice {
    /**
     * What Stop does: ending every session in which this phone is controlled.
     * Set it to `node::stopAll`. Without it the phone lets nobody in, because
     * the button would do nothing.
     */
    @Volatile
    var onStop: (() -> Unit)? = null

    private const val CHANNEL = "host"
    internal const val ID = 0x4641
    private var context: Context? = null
    private var name: String? = null
    private var uses = 0

    /** `by` is the name of the device that controls this phone. */
    @Synchronized
    fun show(context: Context, by: String) {
        this.context = context.applicationContext
        name = by
        post()
    }

    @Synchronized
    fun hide() {
        name = null
        post()
    }

    /** False when the owner switched farhand's notifications off. The phone can't be controlled then. */
    fun canShow(context: Context): Boolean {
        val manager = context.getSystemService(NotificationManager::class.java)
        val channel = manager.getNotificationChannel(CHANNEL)
        return manager.areNotificationsEnabled() &&
            (channel == null || channel.importance != NotificationManager.IMPORTANCE_NONE)
    }

    @Synchronized
    internal fun begin(context: Context) {
        this.context = context.applicationContext
        uses++
        post()
    }

    @Synchronized
    internal fun end() {
        uses = (uses - 1).coerceAtLeast(0)
        post()
    }

    /** True while the phone is in use and the notice has to stay. */
    @get:Synchronized
    internal val wanted: Boolean get() = uses > 0 || name != null

    @Synchronized
    internal fun build(context: Context): Notification {
        val manager = context.getSystemService(NotificationManager::class.java)
        val title = context.getString(R.string.host_notice_channel)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, title, NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) },
        )
        val by = name
        return Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.host_notice)
            .setContentTitle(
                if (by == null) context.getString(R.string.host_notice_title)
                else context.getString(R.string.host_notice_title_by, by),
            )
            .setContentText(context.getString(R.string.host_notice_text))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(
                Notification.Action.Builder(
                    null,
                    context.getString(R.string.host_notice_stop),
                    pending(context, HostNoticeReceiver.STOP),
                ).build(),
            )
            // Since Android 14 an ongoing notification can be swiped away.
            .setDeleteIntent(pending(context, HostNoticeReceiver.GONE))
            .build()
    }

    @Synchronized
    internal fun post() {
        val context = context ?: return
        val manager = context.getSystemService(NotificationManager::class.java)
        if (wanted) manager.notify(ID, build(context)) else manager.cancel(ID)
    }

    private fun pending(context: Context, action: String): PendingIntent = PendingIntent.getBroadcast(
        context,
        0,
        Intent(action, null, context, HostNoticeReceiver::class.java),
        PendingIntent.FLAG_IMMUTABLE,
    )
}

/** The notice's Stop button, the notice being swiped away, and the owner switching notices off. */
class HostNoticeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            STOP -> HostNotice.onStop?.invoke()
            GONE -> HostNotice.post()
            // Whoever controls the phone can switch them off as well, and go on unseen.
            NotificationManager.ACTION_APP_BLOCK_STATE_CHANGED,
            NotificationManager.ACTION_NOTIFICATION_CHANNEL_BLOCK_STATE_CHANGED ->
                if (HostNotice.wanted && !HostNotice.canShow(context)) HostNotice.onStop?.invoke()
        }
    }

    internal companion object {
        const val STOP = "com.yrfns.farhand.host.STOP"
        const val GONE = "com.yrfns.farhand.host.GONE"
    }
}
