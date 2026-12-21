package com.yrfns.phase0

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.graphics.Point
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.Image
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.view.Display

/**
 * Captures the screen at a small size and writes down when the capture lives, stops or turns black.
 * It looks at brightness only and keeps no picture.
 */
class CaptureService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private var projection: MediaProjection? = null
    private var display: VirtualDisplay? = null
    private var reader: ImageReader? = null
    private var frames = 0
    private var picture = Picture.NONE
    private var lastLine = ""

    private enum class Picture(val text: String) {
        NONE("no new picture"),
        BLACK("a black picture"),
        REAL("a real picture"),
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        val data = intent?.data()
        if (data == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        release()
        capture(intent.getIntExtra(RESULT, 0), data)
        Memory(this).captureBoot = Phone.bootCount(this)
        handler.removeCallbacks(report)
        handler.postDelayed(report, REPORT_MILLIS)
        return START_NOT_STICKY
    }

    @Suppress("DEPRECATION") // The typed version is missing on Android 12 and older.
    private fun Intent.data(): Intent? = getParcelableExtra(DATA)

    private fun capture(result: Int, data: Intent) {
        val projection = getSystemService(MediaProjectionManager::class.java).getMediaProjection(result, data) ?: return
        this.projection = projection
        projection.registerCallback(stopped, handler)
        val size = Point()
        @Suppress("DEPRECATION") // WindowMetrics needs Android 11.
        getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealSize(size)
        val (width, height) = size.x / SHRINK to size.y / SHRINK
        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 3)
        this.reader = reader
        reader.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::look) }, handler)
        display = projection.createVirtualDisplay(
            "phase0",
            width,
            height,
            resources.configuration.densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            reader.surface,
            null,
            null,
        )
        Results.add(this, "Capture started. Now lock the phone, wake it, open the PIN pad, unlock")
    }

    private fun look(image: Image) {
        frames++
        val plane = image.planes[0]
        var bright = 0
        var seen = 0
        // The top tenth is left out: the status bar stays visible over a black app.
        for (y in image.height / 10 until image.height step SAMPLE_STEP) {
            for (x in 0 until image.width step SAMPLE_STEP) {
                val at = y * plane.rowStride + x * plane.pixelStride
                if ((0..2).any { (plane.buffer.get(at + it).toInt() and 0xff) > BLACK_LEVEL }) bright++
                seen++
            }
        }
        picture = if (bright * 100 > seen) Picture.REAL else Picture.BLACK
    }

    private val report = object : Runnable {
        override fun run() {
            val line = "${phoneState()}: ${if (frames > 0) picture.text else Picture.NONE.text}"
            if (line != lastLine) Results.add(this@CaptureService, "Capture alive, $line")
            lastLine = line
            frames = 0
            handler.postDelayed(this, REPORT_MILLIS)
        }
    }

    private fun phoneState(): String {
        val on = getSystemService(PowerManager::class.java).isInteractive
        val locked = getSystemService(KeyguardManager::class.java).isKeyguardLocked
        return "screen ${if (on) "on" else "off"}, ${if (locked) "locked" else "unlocked"}"
    }

    private val stopped = object : MediaProjection.Callback() {
        override fun onStop() {
            Results.add(this@CaptureService, "Capture STOPPED by Android or by you, ${phoneState()}")
            stopSelf()
        }
    }

    private fun release() {
        projection?.unregisterCallback(stopped)
        display?.release()
        reader?.close()
        projection?.stop()
        projection = null
        display = null
        reader = null
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        release()
        super.onDestroy()
    }

    private fun notification(): Notification {
        val channel = NotificationChannel(CHANNEL, "Capture test", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentTitle("The capture test is watching the screen")
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val CHANNEL = "capture"
        private const val RESULT = "result"
        private const val DATA = "data"
        private const val REPORT_MILLIS = 2_000L
        private const val SHRINK = 4
        private const val SAMPLE_STEP = 8
        private const val BLACK_LEVEL = 24

        fun intent(context: Context, result: Int, data: Intent): Intent =
            Intent(context, CaptureService::class.java).putExtra(RESULT, result).putExtra(DATA, data)
    }
}
