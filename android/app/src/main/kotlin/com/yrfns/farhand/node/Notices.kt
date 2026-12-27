package com.yrfns.farhand.node

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import com.yrfns.farhand.R
import com.yrfns.farhand.home.HomeActivity

/**
 * What the core has to say while no screen of the app is there to say it, such as that a device
 * looks through this phone's files.
 */
class Notices(private val context: Context, holder: NodeHolder) {
    init {
        holder.watch { if (it is NodeEvent.Notice && !holder.isVisible) tell(it.text) }
    }

    private fun tell(text: String) {
        val notice = Notification.Builder(context, Channels.NOTICES)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.accent))
            .setContentTitle(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(HomeActivity.front(context))
            .setAutoCancel(true)
            .build()
        // Each text has its own place: the next one mustn't hide who looked at the files.
        context.getSystemService(NotificationManager::class.java).notify(text, Channels.NOTICE_ID, notice)
    }
}
