package com.yrfns.phase0

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast

class MainActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var memory: Memory
    private lateinit var status: TextView
    private lateinit var results: TextView
    private lateinit var address: EditText
    private lateinit var code: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        memory = Memory(this)
        takeToken(intent)
        status = TextView(this)
        results = TextView(this).apply { setTextIsSelectable(true) }
        address = EditText(this).apply {
            hint = getString(R.string.pc_address)
            setText(memory.pc)
        }
        code = EditText(this).apply {
            hint = getString(R.string.pc_code)
            inputType = InputType.TYPE_CLASS_NUMBER
        }
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(PADDING, PADDING, PADDING, PADDING)
            addView(status)
            addView(button(R.string.start_capture) { startActivity(ConsentActivity.intent(this@MainActivity)) })
            addView(button(R.string.stop_capture) { stopService(Intent(this@MainActivity, CaptureService::class.java)) })
            addView(button(R.string.start_touch) { startActivity(Intent(this@MainActivity, TouchTestActivity::class.java)) })
            addView(address)
            addView(code)
            addView(button(R.string.start_speed) { speedTest() })
            addView(button(R.string.share) { share() })
            addView(button(R.string.clear) { Results.clear(this@MainActivity) })
            addView(results)
        }
        setContentView(ScrollView(this).apply { addView(column) })
        keepClearOfBars(column)
        askForPermissions()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        takeToken(intent)
    }

    /** The setup script starts the helper and hands the app the same token. */
    private fun takeToken(intent: Intent) {
        intent.getStringExtra("helper_token")?.let { memory.helperToken = it }
    }

    private fun button(text: Int, action: () -> Unit): View = Button(this).apply {
        setText(text)
        setAllCaps(false)
        setOnClickListener { action() }
    }

    /** Apps draw under the status bar since Android 15. */
    private fun keepClearOfBars(view: View) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        view.setOnApplyWindowInsetsListener { v, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
            v.setPadding(PADDING, PADDING + bars.top, PADDING, PADDING + bars.bottom)
            insets
        }
    }

    private fun askForPermissions() {
        val wanted = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) add(POST_NOTIFICATIONS)
            if (Build.VERSION.SDK_INT >= LOCAL_NETWORK_SDK) add(LOCAL_NETWORK)
        }.filter { checkSelfPermission(it) != PERMISSION_GRANTED }
        if (wanted.isNotEmpty()) requestPermissions(wanted.toTypedArray(), 1)
    }

    private fun speedTest() {
        val pc = address.text.toString().trim()
        val digits = code.text.toString().trim()
        if (pc.isEmpty() || digits.length != CODE_LENGTH) {
            Toast.makeText(this, R.string.need_address, Toast.LENGTH_LONG).show()
            return
        }
        memory.pc = pc
        startActivity(SpeedTestActivity.intent(this, pc, digits))
    }

    private fun share() {
        val text = "${Phone.name()}\n${status.text}\n\n${Results.read(this)}"
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
        startActivity(Intent.createChooser(send, null))
    }

    private val refresh = object : Runnable {
        override fun run() {
            status.text = listOf(
                "Capture without a prompt: ${if (Phone.captureAllowed(this@MainActivity)) "set up" else "not set up"}",
                "Accessibility service: ${if (TouchService.running != null) "on" else "off"}",
            ).joinToString("\n")
            val text = Results.read(this@MainActivity)
            // Setting the same text again would drop a selection.
            if (results.text.toString() != text) results.text = text
            handler.postDelayed(this, 1_000)
        }
    }

    override fun onResume() {
        super.onResume()
        handler.post(refresh)
    }

    override fun onPause() {
        handler.removeCallbacks(refresh)
        super.onPause()
    }

    private companion object {
        const val PADDING = 32
        const val CODE_LENGTH = 6
        const val LOCAL_NETWORK_SDK = 37
        const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
    }
}
