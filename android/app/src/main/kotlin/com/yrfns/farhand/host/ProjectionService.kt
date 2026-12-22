package com.yrfns.farhand.host

import android.app.Activity
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjectionManager
import android.os.IBinder
import com.yrfns.farhand.core.BackendException

/**
 * Android shares the screen only while an app shows that it does, with a
 * service of this kind. [Projection] has the rest.
 */
class ProjectionService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val projection = Projection.of(this)
        try {
            startForeground(HostNotice.ID, HostNotice.build(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
            val data = intent?.getParcelableExtra(DATA, Intent::class.java)
            val result = intent?.getIntExtra(RESULT, Activity.RESULT_CANCELED) ?: Activity.RESULT_CANCELED
            val share = data?.let {
                getSystemService(MediaProjectionManager::class.java).getMediaProjection(result, it)
            }
            if (share == null) {
                fail(projection, "it gave no share")
            } else if (!projection.started(share)) {
                share.stop()
                stopSelf()
            }
        } catch (e: RuntimeException) {
            // SecurityException and IllegalStateException: the yes was used up, or came too late.
            fail(projection, e.message)
        }
        return START_NOT_STICKY
    }

    private fun fail(projection: Projection, why: String?) {
        projection.refused(BackendException(BackendException.Kind.Failed, "Android can't share the screen: $why"))
        stopSelf()
    }

    override fun onDestroy() {
        // The notice belongs to the session, which may go on without the screen.
        stopForeground(if (HostNotice.wanted) STOP_FOREGROUND_DETACH else STOP_FOREGROUND_REMOVE)
        HostNotice.post()
        super.onDestroy()
    }

    internal companion object {
        private const val RESULT = "result"
        private const val DATA = "data"

        fun intent(context: Context, result: Int, data: Intent): Intent =
            Intent(context, ProjectionService::class.java).putExtra(RESULT, result).putExtra(DATA, data)
    }
}
