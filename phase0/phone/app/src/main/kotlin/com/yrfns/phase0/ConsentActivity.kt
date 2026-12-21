package com.yrfns.phase0

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock

/** Asks Android for the screen, notes whether a prompt was needed, and starts the capture. */
class ConsentActivity : Activity() {
    private var askedAt = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        askedAt = savedInstanceState?.getLong(ASKED_AT) ?: SystemClock.elapsedRealtime()
        if (savedInstanceState != null) return
        val manager = getSystemService(MediaProjectionManager::class.java)
        val request = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
        } else {
            manager.createScreenCaptureIntent()
        }
        @Suppress("DEPRECATION") // The replacement is in AndroidX, which this test does without.
        startActivityForResult(request, 1)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putLong(ASKED_AT, askedAt)
    }

    @Deprecated("The replacement is in AndroidX, which this test does without.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        val took = SystemClock.elapsedRealtime() - askedAt
        val setUp = if (Phone.captureAllowed(this)) "setup done" else "setup NOT done"
        if (resultCode == RESULT_OK && data != null) {
            // Nobody reads and answers a prompt this fast.
            val prompt = if (took < NO_PROMPT_MILLIS) "without a prompt" else "after a prompt"
            Results.add(this, "Capture allowed $prompt ($took ms, $setUp)")
            startForegroundService(CaptureService.intent(this, resultCode, data))
        } else {
            Results.add(this, "Capture was refused ($took ms, $setUp)")
        }
        finish()
    }

    companion object {
        private const val ASKED_AT = "askedAt"
        private const val NO_PROMPT_MILLIS = 700L

        fun intent(context: Context): Intent =
            Intent(context, ConsentActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
}
