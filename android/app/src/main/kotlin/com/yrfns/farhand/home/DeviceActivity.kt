package com.yrfns.farhand.home

import android.content.Context
import android.content.Intent
import android.widget.LinearLayout
import com.yrfns.farhand.R
import com.yrfns.farhand.core.PairedDevice
import com.yrfns.farhand.core.Platform
import com.yrfns.farhand.ui.rightsRows
import com.yrfns.farhand.files.BrowseActivity
import com.yrfns.farhand.files.SendActivity
import com.yrfns.farhand.files.sendClipboard
import com.yrfns.farhand.host.AllFiles
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.settings.checkName
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.askText
import com.yrfns.farhand.ui.askYes
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.wide
import com.yrfns.farhand.viewer.ViewerActivity

fun Context.platformName(platform: Platform): String = getString(
    when (platform) {
        Platform.Windows -> R.string.platform_windows
        Platform.Linux -> R.string.platform_linux
        Platform.Android -> R.string.platform_android
    },
)

/** One paired device: what it may do on this phone, its name, and what to do with it. */
class DeviceActivity : FarhandActivity() {
    private val id get() = intent.getStringExtra(ID).orEmpty()
    private var body: LinearLayout? = null
    private var shown: PairedDevice? = null
    private var shownAsleep = false
    private var shownLacks: List<String> = emptyList()
    private var shownClosed = false

    override fun onOpen() = Unit

    override fun onShow() = refresh()

    override fun onNode(event: NodeEvent) {
        if (event in setOf(NodeEvent.Devices, NodeEvent.Nearby, NodeEvent.Sessions, NodeEvent.Host)) refresh()
    }

    private fun refresh() {
        val device = holder.device(id)
        if (device == null) {
            // Forgotten here or over there. While the node starts there is nothing to show yet.
            if (holder.node != null) finish()
            return
        }
        val asleep = holder.mayWake(device)
        // Only for a device that may see or touch this phone.
        val lacks = if (device.rights.view || device.rights.control) app.host.lacks() else emptyList()
        val closed = device.rights.browse && !AllFiles.allowed()
        if (device == shown && asleep == shownAsleep && lacks == shownLacks && closed == shownClosed) return
        shown = device
        shownAsleep = asleep
        shownLacks = lacks
        shownClosed = closed
        root.removeAllViews()
        body = page(device.name).apply { fill(device) }
    }

    private fun LinearLayout.fill(device: PairedDevice) {
        addView(label(platformName(device.platform), 14f, R.color.ink_soft), wide(start = 4))
        addView(button(getString(R.string.connect), main = true) { connect(device) }, wide(top = 16))
        if (shownAsleep) addView(button(getString(R.string.wake)) { wake(device) }, wide(top = 8))
        addView(button(getString(R.string.send_files)) { sendFiles(device) }, wide(top = 8))
        addView(button(getString(R.string.send_folder)) { startActivity(SendActivity.folderIntent(this@DeviceActivity, device.id)) }, wide(top = 8))
        addView(button(getString(R.string.get_files)) { getFiles(device) }, wide(top = 8))
        addView(button(getString(R.string.send_clipboard)) { sendClipboard(device.id) }, wide(top = 8))
        if (shownLacks.isNotEmpty()) card(getString(R.string.lacks_title, device.name)) {
            row(shownLacks.joinToString(getString(R.string.comma)), getString(R.string.lacks_help)) {
                startActivity(
                    Intent(this@DeviceActivity, HomeActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                )
            }
        }
        if (shownClosed) card(getString(R.string.files_closed_title, device.name)) {
            row(getString(R.string.allow_all_files), getString(R.string.allow_all_files_why)) {
                if (!AllFiles.ask(this@DeviceActivity)) notice(getString(R.string.no_such_screen))
            }
        }
        card(getString(R.string.may_do_here, device.name)) {
            rightsRows(device.rights) { rights ->
                // The switch already shows it. Building the page anew would lose the place in it.
                val opened = rights.browse && shown?.rights?.browse == false
                shown = shown?.copy(rights = rights)
                if (holder.ask { it.setRights(device.id, rights) } == null) {
                    shown = null
                    refresh()
                } else if (opened && !AllFiles.allowed()) {
                    // The right is worth nothing without it.
                    AllFiles.ask(this@DeviceActivity)
                }
            }
        }
        card {
            row(getString(R.string.rename), device.name) { rename(device) }
            row(getString(R.string.forget), getString(R.string.forget_why)) { forget(device) }
        }
        card {
            row(getString(R.string.device_key), device.id.chunked(8).joinToString(" "))
        }
    }

    private fun connect(device: PairedDevice) =
        app.lock.beforeConnecting(this, getString(R.string.connect_to, device.name)) {
            startActivity(ViewerActivity.intent(this, device.id))
        }

    private fun getFiles(device: PairedDevice) =
        app.lock.beforeConnecting(this, getString(R.string.connect_to, device.name)) {
            startActivity(BrowseActivity.intent(this, device.id))
        }

    private fun wake(device: PairedDevice) {
        if (holder.ask { it.wake(device.id) } != null) notice(getString(R.string.waking, device.name))
    }

    private fun sendFiles(device: PairedDevice) = startActivity(SendActivity.intent(this, device.id))

    private fun rename(device: PairedDevice) = askText(getString(R.string.rename), null, device.name) { text ->
        val name = checkName(text)
        if (name == null) getString(R.string.bad_name) else {
            holder.ask { it.rename(device.id, name) }
            null
        }
    }

    private fun forget(device: PairedDevice) =
        askYes(getString(R.string.forget_title, device.name), getString(R.string.forget_why), getString(R.string.forget)) {
            if (holder.ask { it.unpair(device.id) } != null) finish()
        }

    companion object {
        private const val ID = "device"

        fun intent(context: Context, device: String): Intent =
            Intent(context, DeviceActivity::class.java).putExtra(ID, device)
    }
}
