package com.yrfns.farhand.node

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import com.yrfns.farhand.R

/** The kinds of notifications, which the owner can tell apart in Android's settings. */
object Channels {
    const val STATUS = "status"
    const val ASKS = "asks"
    const val FILES = "files"
    const val NOTICES = "notices"

    const val STATUS_ID = 1
    const val FILES_ID = 2
    const val WANTED_ID = 3
    const val NOTICE_ID = 4
    /** Each question has its own, from here up. */
    const val ASK_ID = 1_000

    fun create(context: Context) {
        fun channel(id: String, name: Int, importance: Int) =
            NotificationChannel(id, context.getString(name), importance)
        context.getSystemService(NotificationManager::class.java).createNotificationChannels(
            listOf(
                channel(STATUS, R.string.channel_status, NotificationManager.IMPORTANCE_LOW),
                channel(ASKS, R.string.channel_asks, NotificationManager.IMPORTANCE_HIGH),
                channel(FILES, R.string.channel_files, NotificationManager.IMPORTANCE_DEFAULT),
                channel(NOTICES, R.string.channel_notices, NotificationManager.IMPORTANCE_DEFAULT),
            ),
        )
    }
}
