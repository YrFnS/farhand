package com.yrfns.farhand.files

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import com.yrfns.farhand.HostGate
import com.yrfns.farhand.R
import com.yrfns.farhand.node.Channels
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder

/**
 * A device that controls this phone wants files from it. Whoever holds either of the two picks them
 * on this phone's screen.
 */
class WantedFiles(private val context: Context, holder: NodeHolder, private val host: HostGate) {
    private val main = Handler(Looper.getMainLooper())

    init {
        holder.watch { event ->
            // One such screen is enough.
            if (event is NodeEvent.FilesWanted && !SendActivity.isPicking) {
                show(event.device, holder.device(event.device)?.name ?: return@watch)
            }
        }
    }

    private fun show(device: String, name: String) {
        val intent = SendActivity.intent(context, device).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        host.open(intent)
        // Android says nothing when it doesn't let the app show a screen.
        main.postDelayed({ if (!SendActivity.isPicking) tell(intent, name) }, SHOWN_AFTER_MILLIS)
    }

    private fun tell(intent: Intent, name: String) {
        val notice = Notification.Builder(context, Channels.ASKS)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.accent))
            .setContentTitle(context.getString(R.string.files_wanted, name))
            .setContentText(context.getString(R.string.files_wanted_text))
            .setContentIntent(
                PendingIntent.getActivity(
                    context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                ),
            )
            .setAutoCancel(true)
            .build()
        context.getSystemService(NotificationManager::class.java).notify(Channels.WANTED_ID, notice)
    }

    private companion object {
        const val SHOWN_AFTER_MILLIS = 1_500L
    }
}
