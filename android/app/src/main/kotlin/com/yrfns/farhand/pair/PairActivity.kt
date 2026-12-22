package com.yrfns.farhand.pair

import android.Manifest.permission.CAMERA
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.net.Uri
import android.os.CountDownTimer
import android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS
import android.text.InputType
import android.view.Gravity
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.widget.FrameLayout
import android.widget.LinearLayout
import com.yrfns.farhand.R
import com.yrfns.farhand.core.NearbyDevice
import com.yrfns.farhand.core.Node
import com.yrfns.farhand.core.PairingOffer
import com.yrfns.farhand.home.DeviceActivity
import com.yrfns.farhand.node.LocalNetwork
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.settings.checkCode
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.askText
import com.yrfns.farhand.ui.askYes
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.tell
import com.yrfns.farhand.ui.wide

/**
 * Pairs this phone with another device: by showing a code, by scanning one, or by typing one.
 *
 * A `farhand:pair` link is only ever taken from our own scanner. It is deliberately not a link
 * that Android opens this app for: any web page or message could then offer one, and a hurried
 * tap would pair this phone with a stranger's device.
 */
class PairActivity : FarhandActivity() {
    private lateinit var body: LinearLayout
    private var countdown: CountDownTimer? = null
    private var offered = false
    private var scanner: Scanner? = null
    private var scanning = false
    private var listed: List<NearbyDevice> = emptyList()
    private var askedForNetwork = false

    override fun onOpen() {
        // The code is a key to this phone, so it stays out of screenshots and other apps' eyes.
        window.addFlags(FLAG_SECURE or FLAG_KEEP_SCREEN_ON)
        body = page(getString(R.string.pair))
        choices()
    }

    override fun onShow() {
        // Without it Android 17 lets nothing on this network be found or reached, and says nothing.
        if (askedForNetwork || !LocalNetwork.missing(this)) return
        askedForNetwork = true
        requestPermissions(arrayOf(LocalNetwork.PERMISSION), NETWORK_ASK)
    }

    override fun onHide() {
        // Pairing is open only while its owner looks at it.
        closeOffer()
        choices()
    }

    override fun onNode(event: NodeEvent) {
        when (event) {
            NodeEvent.Nearby -> if (!offered && !scanning && strangers() != listed) choices()
            is NodeEvent.Paired -> {
                offered = false
                finish()
                startActivity(DeviceActivity.intent(this, event.device.id))
            }
            is NodeEvent.PairingFailed -> tell(getString(R.string.pairing_failed), event.reason)
            NodeEvent.PairingClosed -> if (offered) {
                closeOffer()
                choices()
            }
            else -> Unit
        }
    }

    private fun choices() {
        stopScanning()
        body.removeAllViews()
        body.card(getString(R.string.pair_scan_title)) {
            row(getString(R.string.pair_scan_help))
            addView(button(getString(R.string.pair_scan), main = true, press = ::scan), wide(top = 4))
        }
        body.card(getString(R.string.pair_show_title)) {
            row(getString(R.string.pair_show_help))
            addView(button(getString(R.string.pair_show), press = ::offer), wide(top = 4))
        }
        body.card(getString(R.string.pair_type_title)) {
            val strangers = strangers().also { listed = it }
            row(getString(if (strangers.isEmpty()) R.string.pair_type_none else R.string.pair_type_help))
            strangers.forEach { device ->
                // Nothing proves this name before pairing, so part of the key goes with it.
                row(device.name, getString(R.string.device_key_start, device.id.take(8))) { typeCode(device) }
            }
        }
    }

    private fun strangers() = holder.nearby.filter { !it.paired }

    private fun offer() {
        val offer = holder.ask { it.openPairing() } ?: return
        offered = true
        body.removeAllViews()
        body.card {
            addView(label(getString(R.string.pair_offer_help)), wide(top = 8))
            val qr = QrView(context, Node.drawQr(offer.link)).apply {
                contentDescription = getString(R.string.pair_qr)
            }
            addView(qr, wide(top = 16))
            addView(label(getString(R.string.pair_or_type), 14f, R.color.ink_soft), wide(top = 16))
            addView(
                label(offer.code.chunked(4).joinToString(" "), 34f, bold = true).apply {
                    // Digits run left to right in every language. Read out one by one.
                    textDirection = android.view.View.TEXT_DIRECTION_LTR
                    contentDescription = offer.code.toList().joinToString(" ")
                    letterSpacing = 0.08f
                },
                wide(),
            )
            val left = label("", 14f, R.color.ink_soft)
            addView(left, wide(top = 4))
            count(offer) { left.text = getString(R.string.pair_time_left, it) }
            addView(
                button(getString(R.string.cancel)) {
                    closeOffer()
                    choices()
                },
                wide(top = 16),
            )
        }
    }

    private fun count(offer: PairingOffer, show: (String) -> Unit) {
        countdown?.cancel()
        countdown = object : CountDownTimer(offer.seconds * 1_000L, 1_000) {
            override fun onTick(left: Long) {
                val seconds = (left + 999) / 1_000
                show(String.format(resources.configuration.locales[0], "%d:%02d", seconds / 60, seconds % 60))
            }

            // The core closes the offer by itself and says so.
            override fun onFinish() = Unit
        }.start()
    }

    private fun closeOffer() {
        countdown?.cancel()
        countdown = null
        if (offered && holder.node != null) holder.ask { it.closePairing() }
        offered = false
    }

    private fun typeCode(device: NearbyDevice) = askText(
        getString(R.string.pair_code_title, device.name),
        getString(R.string.pair_code_hint),
        "",
        InputType.TYPE_CLASS_PHONE,
        R.string.pair_now,
    ) { text ->
        val code = checkCode(text)
        if (code == null) getString(R.string.pair_code_bad) else {
            if (holder.ask { it.pairWithCode(device.id, code) } != null) notice(getString(R.string.pairing))
            null
        }
    }

    private fun scan() {
        // Reading a code needs the core as well.
        if (holder.ask { it.id } == null) return
        if (checkSelfPermission(CAMERA) != PERMISSION_GRANTED) return requestPermissions(arrayOf(CAMERA), CAMERA_ASK)
        stopScanning()
        scanning = true
        body.removeAllViews()
        val view = SurfaceView(this)
        view.holder.setFixedSize(Scanner.WIDTH, Scanner.HEIGHT)
        view.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) = startScanner(holder.surface)
            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit
            override fun surfaceDestroyed(holder: SurfaceHolder) = closeScanner()
        })
        val turned = resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_PORTRAIT
        val long = resources.displayMetrics.heightPixels * 6 / 10
        val short = long * Scanner.HEIGHT / Scanner.WIDTH
        val size = if (turned) FrameLayout.LayoutParams(short, long) else FrameLayout.LayoutParams(long, short)
        body.addView(label(getString(R.string.pair_scan_now)), body.wide(top = 8))
        body.addView(
            FrameLayout(this).apply { addView(view, size.apply { gravity = Gravity.CENTER_HORIZONTAL }) },
            body.wide(top = 12),
        )
        body.addView(button(getString(R.string.cancel), press = ::choices), body.wide(top = 16))
    }

    private fun startScanner(surface: Surface) {
        scanner = Scanner(
            this,
            surface,
            found = { text -> if (text.startsWith(LINK)) runOnUiThread { scanned(text) } },
            failed = {
                runOnUiThread {
                    if (!scanning) return@runOnUiThread
                    choices()
                    notice(getString(R.string.camera_failed))
                }
            },
        ).apply { open() }
    }

    /** Comes again for each picture that still shows the code. The first counts. */
    private fun scanned(link: String) {
        if (!scanning) return
        choices()
        // A code on a poster or a web page is as easy to scan as one's own.
        askYes(getString(R.string.pair_scanned_title), getString(R.string.pair_scanned_text), getString(R.string.pair)) {
            if (holder.ask { it.pairWithLink(link) } != null) notice(getString(R.string.pairing))
        }
    }

    private fun stopScanning() {
        scanning = false
        closeScanner()
    }

    private fun closeScanner() {
        scanner?.close()
        scanner = null
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        if (requestCode == NETWORK_ASK && LocalNetwork.missing(this)) notice(getString(R.string.network_needed))
        if (requestCode != CAMERA_ASK || grantResults.isEmpty()) return
        when {
            grantResults[0] == PERMISSION_GRANTED -> scan()
            shouldShowRequestPermissionRationale(CAMERA) -> notice(getString(R.string.camera_needed))
            // Android doesn't ask a third time.
            else -> startActivity(
                Intent(ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
            )
        }
    }

    private companion object {
        const val CAMERA_ASK = 1
        const val NETWORK_ASK = 2
        const val LINK = "farhand:pair"
    }
}
