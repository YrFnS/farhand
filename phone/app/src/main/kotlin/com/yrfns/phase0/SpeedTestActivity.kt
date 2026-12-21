package com.yrfns.phase0

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import java.io.IOException
import kotlin.concurrent.thread
import kotlin.math.min

/** Shows the PC's whole screen and measures the way from a tap to the changed picture. */
class SpeedTestActivity : Activity(), SurfaceHolder.Callback {
    private val main = Handler(Looper.getMainLooper())
    private val sending = HandlerThread("sending").apply { start() }
    private val sender = Handler(sending.looper)
    private lateinit var root: FrameLayout
    private lateinit var screen: SurfaceView
    private lateinit var label: TextView
    private lateinit var test: SpeedTest
    private var link: Link? = null
    private var video: Video? = null
    private var pings = 0
    private var pingAt = 0L
    private val trips = mutableListOf<Double>()

    @Volatile private var frames = 0
    @Volatile private var closing = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        screen = SurfaceView(this)
        label = TextView(this).apply {
            text = getString(R.string.connecting)
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.argb(180, 0, 0, 0))
            setPadding(24, 12, 24, 12)
        }
        root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(screen, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER))
            addView(label, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.START))
        }
        setContentView(root)
        screen.holder.addCallback(this)
        test = SpeedTest { number -> sender.post { quietly { link?.tap(number) } } }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val host = intent.getStringExtra(HOST).orEmpty()
        val code = intent.getStringExtra(CODE).orEmpty()
        thread(name = "network") {
            try {
                val link = Link.open(host, PORT, code)
                if (closing) return@thread link.close()
                main.post { fit(link.width, link.height) }
                val video = Video(holder.surface, link.width, link.height, test::shown, ::fail)
                this.link = link
                this.video = video
                Results.add(this, "Speed test: ${link.width}x${link.height}, decoder ${video.description}")
                test.start(System.nanoTime())
                main.post(tick)
                link.read(Incoming(video))
            } catch (e: IOException) {
                fail(e.message ?: e.toString())
            }
        }
    }

    private inner class Incoming(private val video: Video) : Link.Listener {
        private var number = 0L

        override fun onConfig(data: ByteArray) = video.config(data)

        override fun onFrame(data: ByteArray, times: PcTimes?) {
            number++
            frames++
            if (times != null) test.arrived(number, times)
            video.frame(data, number)
        }

        override fun onPong(number: Int) {
            if (number == pings) trips += (System.nanoTime() - pingAt) / 1e6
        }
    }

    /** The whole PC screen, as large as fits, never cropped. */
    private fun fit(width: Int, height: Int) {
        val scale = min(root.width.toFloat() / width, root.height.toFloat() / height)
        screen.layoutParams = FrameLayout.LayoutParams((width * scale).toInt(), (height * scale).toInt(), Gravity.CENTER)
    }

    private val tick = object : Runnable {
        private var ticks = 0

        override fun run() {
            test.tick(System.nanoTime())
            if (ticks % TICKS_PER_SECOND == 0) {
                val perSecond = frames.also { frames = 0 }
                label.text = if (test.lookOnly) "watching only, $perSecond frames a second" else progress(perSecond)
                sender.post {
                    pings++
                    pingAt = System.nanoTime()
                    quietly { link?.ping(pings) }
                }
            }
            ticks++
            if (test.done && !test.lookOnly) report() else main.postDelayed(this, 1_000L / TICKS_PER_SECOND)
        }
    }

    private fun progress(perSecond: Int) =
        "tap ${test.total.size + test.missed} of ${SpeedTest.TAPS}, $perSecond frames a second\n${test.total.spread()}"

    private fun report() {
        Results.add(
            this,
            "Tap to changed picture: ${test.total.spread()}. Of that on the PC: ${test.pc.spread()}. " +
                "Network there and back, behind the video: ${trips.toList().spread()}. " +
                "${test.total.size} taps seen, ${test.missed} missed",
        )
        close()
    }

    private fun fail(reason: String) {
        main.post {
            if (closing) return@post
            Results.add(this, "Speed test stopped: $reason")
            close()
        }
    }

    private fun close() {
        closing = true
        finish()
    }

    /** A broken connection is reported once, by the reading thread. */
    private fun quietly(send: () -> Unit) {
        try {
            send()
        } catch (_: IOException) {
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        closing = true
        main.removeCallbacksAndMessages(null)
        video?.close()
        sender.post { link?.close() }
        sending.quitSafely()
        finish()
    }

    companion object {
        private const val HOST = "host"
        private const val CODE = "code"
        private const val PORT = 47800
        private const val TICKS_PER_SECOND = 100

        fun intent(context: Context, host: String, code: String): Intent =
            Intent(context, SpeedTestActivity::class.java).putExtra(HOST, host).putExtra(CODE, code)
    }
}
