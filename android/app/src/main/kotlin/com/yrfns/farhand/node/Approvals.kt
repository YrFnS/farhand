package com.yrfns.farhand.node

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import com.yrfns.farhand.R
import com.yrfns.farhand.home.HomeActivity

/**
 * Paired devices that ask to connect and may not do so by themselves. A screen of the app asks if
 * one shows, a notification if none does. Silence is a no, which the core decides.
 */
class Approvals(private val context: Context, private val holder: NodeHolder) {
    /** A screen that can ask. */
    interface Asker {
        fun ask(id: Long, name: String)
        fun over(id: Long)
    }

    private val manager = context.getSystemService(NotificationManager::class.java)
    private val waiting = LinkedHashMap<Long, String>()
    private var asker: Asker? = null

    init {
        holder.watch { event ->
            when (event) {
                is NodeEvent.Asked -> {
                    waiting[event.id] = event.name
                    put(event.id, event.name)
                }
                is NodeEvent.AskedOver -> over(event.id)
                NodeEvent.State -> if (holder.node == null) waiting.keys.toList().forEach(::over)
                else -> Unit
            }
        }
    }

    fun shown(by: Asker) {
        asker = by
        waiting.forEach { (id, name) ->
            manager.cancel(noticeId(id))
            by.ask(id, name)
        }
    }

    fun hidden(by: Asker) {
        if (asker !== by) return
        asker = null
        waiting.forEach { (id, name) ->
            by.over(id)
            put(id, name)
        }
    }

    fun answer(id: Long, yes: Boolean) {
        if (waiting.containsKey(id)) holder.ask { it.answer(id, yes) }
        over(id)
    }

    private fun over(id: Long) {
        waiting.remove(id)
        manager.cancel(noticeId(id))
        asker?.over(id)
    }

    private fun put(id: Long, name: String) = asker?.ask(id, name) ?: manager.notify(noticeId(id), notification(id, name))

    private fun notification(id: Long, name: String): Notification {
        val home = PendingIntent.getActivity(
            context, 0, Intent(context, HomeActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val allow = Notification.Action.Builder(
            null, context.getString(R.string.allow), NoticeActions.intent(context, NoticeActions.ALLOW, id),
        )
            // Whoever finds the phone locked can't let anyone in.
            .setAuthenticationRequired(true)
            .build()
        val deny = Notification.Action.Builder(
            null, context.getString(R.string.deny), NoticeActions.intent(context, NoticeActions.DENY, id),
        ).build()
        return Notification.Builder(context, Channels.ASKS)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.accent))
            .setContentTitle(context.getString(R.string.ask_title, name))
            .setContentText(context.getString(R.string.ask_text))
            .setCategory(Notification.CATEGORY_CALL)
            .setContentIntent(home)
            .setOngoing(true)
            .addAction(deny)
            .addAction(allow)
            .build()
    }

    private fun noticeId(id: Long) = Channels.ASK_ID + (id % 1_000).toInt()
}
