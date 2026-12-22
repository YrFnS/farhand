package com.yrfns.farhand.host

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import com.yrfns.farhand.R
import com.yrfns.farhand.core.BackendException
import java.lang.ref.WeakReference

/**
 * Asks Android for the screen. The owner sees Android's own question, or
 * nothing at all when the setup script has allowed it.
 */
class ConsentActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        shown = true
        now = WeakReference(this)
        if (savedInstanceState != null) return
        val projection = Projection.of(this)
        projection.kept?.let { (result, data) ->
            projection.allowed(result, data)
            finish()
            return
        }
        val manager = getSystemService(MediaProjectionManager::class.java)
        val question = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            // The whole screen, without the choice of a single app.
            manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
        } else {
            manager.createScreenCaptureIntent()
        }
        @Suppress("DEPRECATION") // The replacement is in AndroidX, which farhand does without.
        startActivityForResult(question, QUESTION)
    }

    @Deprecated("The replacement is in AndroidX, which farhand does without.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        val projection = Projection.of(this)
        if (resultCode == RESULT_OK && data != null) {
            projection.allowed(resultCode, data)
        } else {
            val why = "Screen sharing was refused on the phone."
            projection.refused(BackendException(BackendException.Kind.NotAllowed, why))
        }
        finish()
    }

    internal companion object {
        private const val QUESTION = 1
        private const val CHANNEL = "host_ask"
        private const val NOTICE = 0x4642
        private const val NOTICED_AFTER_MILLIS = 1_500L
        private val main = Handler(Looper.getMainLooper())

        /** The question reached the screen. */
        @Volatile
        private var shown = false

        /** On the main thread. */
        private var now = WeakReference<ConsentActivity>(null)

        /**
         * Android lets an app that isn't open show a window only when it has a
         * running accessibility service, and says nothing when it doesn't let
         * it. So there is a notification to tap if nothing came up.
         */
        fun open(context: Context) {
            shown = false
            Wake.screen(context)
            val intent = Intent(context, ConsentActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            main.post { (TouchService.running ?: context).startActivity(intent) }
            main.postDelayed({ if (!shown) notify(context, intent) }, this, NOTICED_AFTER_MILLIS)
        }

        /** Answered, or given up on. A yes to a question nobody waits for would do nothing. */
        fun over(context: Context) {
            main.post {
                now.get()?.run {
                    finishActivity(QUESTION)
                    finish()
                }
            }
            main.removeCallbacksAndMessages(this)
            context.getSystemService(NotificationManager::class.java).cancel(NOTICE)
        }

        private fun notify(context: Context, intent: Intent) {
            val manager = context.getSystemService(NotificationManager::class.java)
            val title = context.getString(R.string.host_ask_channel)
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, title, NotificationManager.IMPORTANCE_HIGH),
            )
            val notice = Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.host_notice)
                .setContentTitle(context.getString(R.string.host_ask_title))
                .setContentText(context.getString(R.string.host_ask_text))
                .setContentIntent(PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE))
                .setAutoCancel(true)
                .build()
            manager.notify(NOTICE, notice)
        }
    }
}
