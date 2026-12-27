package com.yrfns.farhand.node

import android.app.Notification
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.util.Log
import com.yrfns.farhand.FarhandApp
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Role
import com.yrfns.farhand.home.HomeActivity

/**
 * Tells Android, and the owner, that the app is on the network while no screen of it shows.
 *
 * Its type is `connectedDevice`: the app talks to the owner's other devices over the network,
 * which is what that type is for. It has no time limit, unlike `dataSync`, and needs no reason
 * written for a store, unlike `specialUse`.
 */
class NodeService : Service() {
    private val holder get() = (application as FarhandApp).node
    private val watcher: (NodeEvent) -> Unit = { event ->
        when (event) {
            NodeEvent.State, NodeEvent.Sessions -> show()
            else -> Unit
        }
    }

    override fun onCreate() {
        super.onCreate()
        live = this
        asked = false
        holder.watch(watcher)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Android ends the app if this doesn't happen soon after the start, wanted or not.
        show()
        if (!holder.wantsService) finish()
        return START_STICKY
    }

    private fun show() {
        try {
            startForeground(Channels.STATUS_ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        } catch (e: IllegalStateException) {
            // Restarted by Android at a time when it doesn't let services start.
            Log.w("farhand", "the service can't run now: ${e.javaClass.simpleName}")
            stopSelf()
        }
    }

    private fun finish() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** That someone controls this phone has a notice of its own, with a way to stop it. */
    private fun notification(): Notification {
        val viewers = holder.sessions.filter { it.role == Role.Viewer }
        val title = when {
            viewers.isNotEmpty() -> getString(R.string.status_viewing, viewers.joinToString(getString(R.string.comma)) { it.name })
            holder.wantsReachable || holder.sessions.isNotEmpty() -> getString(R.string.status_reachable)
            else -> getString(R.string.status_files)
        }
        val builder = Notification.Builder(this, Channels.STATUS)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(getColor(R.color.accent))
            .setContentTitle(title)
            .setContentIntent(HomeActivity.front(this))
            .setOngoing(true)
            .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (holder.sessions.isEmpty() && holder.wantsReachable) {
            val off = NoticeActions.intent(this, NoticeActions.UNREACHABLE)
            builder.addAction(Notification.Action.Builder(null, getString(R.string.turn_off), off).build())
        }
        return builder.build()
    }

    override fun onDestroy() {
        holder.unwatch(watcher)
        live = null
        super.onDestroy()
        // Asked for again between the end and now.
        if (holder.wantsService) want(applicationContext, true)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private var live: NodeService? = null
        /** Started, but Android hasn't made it yet. It looks for itself whether it is still wanted. */
        private var asked = false

        fun want(context: Context, want: Boolean) {
            if (!want) {
                live?.finish()
                return
            }
            if (live != null || asked) return
            try {
                context.startForegroundService(Intent(context, NodeService::class.java))
                asked = true
            } catch (e: IllegalStateException) {
                // Not allowed from the background. The next time a screen shows tries again.
                Log.w("farhand", "the service has to wait: ${e.javaClass.simpleName}")
            }
        }
    }
}
