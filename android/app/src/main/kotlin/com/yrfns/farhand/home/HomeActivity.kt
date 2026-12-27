package com.yrfns.farhand.home

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.os.PowerManager
import android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS
import android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS
import android.provider.Settings.ACTION_SECURITY_SETTINGS
import android.provider.Settings.EXTRA_APP_PACKAGE
import android.text.format.DateUtils
import android.view.ViewGroup
import android.widget.LinearLayout
import com.yrfns.farhand.HostGate
import com.yrfns.farhand.R
import com.yrfns.farhand.core.PairedDevice
import com.yrfns.farhand.core.Role
import com.yrfns.farhand.files.TransfersActivity
import com.yrfns.farhand.node.LocalNetwork
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.pair.PairActivity
import com.yrfns.farhand.settings.SettingsActivity
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.iconButton
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.switchRow
import com.yrfns.farhand.ui.tell
import com.yrfns.farhand.ui.wide
import com.yrfns.farhand.viewer.ViewerActivity

/** The paired devices, and how this phone itself is doing. */
class HomeActivity : FarhandActivity() {
    private lateinit var body: LinearLayout
    private var shown: List<Any?> = emptyList()
    private var asked: HostGate.Step? = null

    override fun onOpen() {
        body = page(
            getString(R.string.app_name),
            back = false,
            iconButton(R.drawable.ic_transfers, getString(R.string.transfers)) { open(TransfersActivity::class.java) },
            iconButton(R.drawable.ic_settings, getString(R.string.settings)) { open(SettingsActivity::class.java) },
        )
    }

    override fun onShow() {
        refresh()
    }

    override fun onNode(event: NodeEvent) {
        when (event) {
            NodeEvent.State, NodeEvent.Devices, NodeEvent.Nearby, NodeEvent.Sessions, NodeEvent.Host -> refresh()
            else -> Unit
        }
    }

    /** Builds the page anew, but not under a finger when nothing on it changed. */
    private fun refresh() {
        // This one is needed for every direction, the others only to have this phone controlled.
        val (network, others) = app.host.missing().partition { it.permission == LocalNetwork.PERMISSION }
        val (full, basic) = others.partition { it.full }
        val level = app.host.level()
        val routes = app.host.routes()
        val now = listOf(
            (holder.state as? NodeHolder.State.Failed)?.reason ?: holder.state::class,
            holder.devices, holder.nearby, holder.sessions, app.prefs.reachable, app.lock.possible, notices(), sleeps(),
            app.host.problem(), level.name, (network + others).map { it.title + it.reason },
            routes.map { it.name + it.detail + it.works },
        )
        if (now == shown) return
        shown = now
        body.removeAllViews()
        controlled()
        devices()
        missing(network)
        if (basic.isNotEmpty()) body.card(getString(R.string.to_be_controlled)) { basic.forEach { step(it) } }
        thisPhone(level, routes)
        // An offer and not a fault: the phone can be controlled without it.
        if (full.isNotEmpty()) body.card(getString(R.string.full_title)) {
            row(getString(R.string.full_what), getString(R.string.full_cost)) {
                tell(getString(R.string.full_title), getString(R.string.full_how))
            }
            full.forEach { step(it) }
        }
    }

    private fun controlled() {
        val hosts = holder.sessions.filter { it.role == Role.Host }
        if (hosts.isEmpty()) return
        body.card {
            row(getString(R.string.status_controlled, hosts.joinToString(getString(R.string.comma)) { it.name }))
            addView(button(getString(R.string.stop), main = true, press = holder::stopControl), wide(top = 4))
        }
    }

    private fun devices() {
        body.card(getString(R.string.your_devices)) {
            if (holder.devices.isEmpty()) row(getString(R.string.no_devices), getString(R.string.no_devices_help))
            holder.devices.forEach { device(it) }
            addView(button(getString(R.string.pair), main = holder.devices.isEmpty()) { open(PairActivity::class.java) }, wide(top = 8))
        }
    }

    private fun ViewGroup.device(device: PairedDevice) {
        val near = holder.nearby.any { it.id == device.id }
        val row = row(device.name, "${platformName(device.platform)} · ${seen(device, near)}") { connect(device) }
        if (near) {
            row.addView(label(getString(R.string.nearby), 13f, R.color.good, bold = true))
        }
        val name = getString(R.string.device_options, device.name)
        row.addView(iconButton(R.drawable.ic_settings, name) { startActivity(DeviceActivity.intent(this@HomeActivity, device.id)) })
    }

    private fun seen(device: PairedDevice, near: Boolean): CharSequence {
        val last = device.lastSeen
        return when {
            near -> getString(R.string.tap_to_connect)
            last == null -> getString(R.string.never_connected)
            else -> getString(R.string.last_seen, DateUtils.getRelativeTimeSpanString(last * 1_000))
        }
    }

    private fun connect(device: PairedDevice) {
        app.lock.beforeConnecting(this, getString(R.string.connect_to, device.name)) {
            startActivity(ViewerActivity.intent(this, device.id))
        }
    }

    private fun missing(steps: List<HostGate.Step>) {
        val noLock = !app.lock.possible
        if (steps.isEmpty() && notices() && !noLock && !sleeps()) return
        body.card(getString(R.string.to_set_up)) {
            steps.forEach { step(it) }
            if (!notices()) {
                val page = Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, packageName)
                step(
                    HostGate.Step(
                        getString(R.string.allow_notices), getString(R.string.allow_notices_why), POST_NOTIFICATIONS, page,
                    ),
                )
            }
            if (noLock) {
                row(getString(R.string.no_screen_lock), getString(R.string.no_screen_lock_why)) {
                    launch(Intent(ACTION_SECURITY_SETTINGS))
                }
            }
            if (sleeps()) {
                row(getString(R.string.no_sleep), getString(R.string.no_sleep_why)) {
                    launch(Intent(ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                }
            }
        }
    }

    private fun ViewGroup.step(step: HostGate.Step) {
        val press = { ask(step) }.takeIf { step.permission != null || step.intent != null }
        row(step.title, step.reason, press)
    }

    private fun thisPhone(level: HostGate.Route, routes: List<HostGate.Route>) {
        body.card(getString(R.string.this_phone)) {
            when (val state = holder.state) {
                is NodeHolder.State.Failed -> row(getString(R.string.node_failed), state.reason) { holder.restart() }
                NodeHolder.State.Starting -> row(getString(R.string.node_starting))
                NodeHolder.State.Off -> row(getString(R.string.node_not_running))
                is NodeHolder.State.On -> Unit
            }
            row(level.name, level.detail)
            switchRow(
                getString(R.string.stay_reachable), getString(R.string.stay_reachable_why), app.prefs.reachable,
                app::stayReachable,
            )
            routes.forEach { route ->
                val row = row(route.name, route.detail, route.step?.let { step -> { ask(step) } })
                val color = if (route.works) R.color.good else R.color.ink_soft
                row.addView(label(getString(if (route.works) R.string.works else R.string.works_not), 13f, color, bold = true))
            }
            val problem = app.host.problem()
            val why = if (problem == null) getString(R.string.report_why) else getString(R.string.report_last, problem)
            row(getString(R.string.report), why, ::shareReport)
        }
    }

    /** Collected away from the main thread, because Android takes a moment to list its encoders. */
    private fun shareReport() {
        val host = app.host
        Thread({
            val text = host.report()
            runOnUiThread {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
                if (!isDestroyed) launch(Intent.createChooser(send, getString(R.string.report)))
            }
        }, "report").start()
    }

    /** In deep sleep Android stops the network of every app that isn't on its list. */
    private fun sleeps() = app.prefs.reachable &&
        !getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

    private fun notices() = getSystemService(NotificationManager::class.java).areNotificationsEnabled()

    /** Asks for a permission, or opens the settings where Android doesn't ask any more. */
    private fun ask(step: HostGate.Step) {
        val permission = step.permission
        if (permission == null || checkSelfPermission(permission) == PERMISSION_GRANTED) {
            step.intent?.let(::launch)
            return
        }
        asked = step
        requestPermissions(arrayOf(permission), ASKED)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        val step = asked.takeIf { requestCode == ASKED } ?: return
        asked = null
        val refused = grantResults.isNotEmpty() && grantResults[0] != PERMISSION_GRANTED
        // After two refusals Android answers no by itself, without showing anything.
        if (refused && !shouldShowRequestPermissionRationale(step.permission.orEmpty())) step.intent?.let(::launch)
        refresh()
    }

    /** Some makers leave out some of Android's settings screens. */
    private fun launch(intent: Intent) = try {
        startActivity(intent)
    } catch (_: ActivityNotFoundException) {
        notice(getString(R.string.no_such_screen))
    }

    private fun open(screen: Class<*>) = startActivity(Intent(this, screen))

    companion object {
        private const val ASKED = 1

        /** Brings the app back as it was left, like its icon does. */
        fun front(context: Context): PendingIntent = PendingIntent.getActivity(
            context,
            0,
            Intent(context, HomeActivity::class.java)
                .setAction(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
