package com.yrfns.farhand.node

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.yrfns.farhand.FarhandApp

/** The buttons of the app's notifications. Not exported: only this app can press them. */
class NoticeActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as FarhandApp
        when (intent.action) {
            ALLOW -> app.approvals.answer(intent.getLongExtra(ID, 0), true)
            DENY -> app.approvals.answer(intent.getLongExtra(ID, 0), false)
            STOP_CONTROL -> app.node.stopControl()
            UNREACHABLE -> app.prefs.reachable = false
        }
    }

    companion object {
        const val ALLOW = "allow"
        const val DENY = "deny"
        const val STOP_CONTROL = "stop"
        const val UNREACHABLE = "unreachable"
        private const val ID = "id"

        fun intent(context: Context, action: String, id: Long = 0): PendingIntent = PendingIntent.getBroadcast(
            context,
            id.toInt(),
            Intent(context, NoticeActions::class.java).setAction(action).putExtra(ID, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}
