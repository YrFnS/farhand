package com.yrfns.farhand.settings

import android.text.InputType
import android.widget.LinearLayout
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Codec
import com.yrfns.farhand.core.CoreException
import com.yrfns.farhand.core.RelayMode
import com.yrfns.farhand.core.Settings
import com.yrfns.farhand.input.TouchMode
import com.yrfns.farhand.node.NodeEvent
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.askText
import com.yrfns.farhand.ui.askYes
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.card
import com.yrfns.farhand.ui.choose
import com.yrfns.farhand.ui.rightsRows
import com.yrfns.farhand.ui.row
import com.yrfns.farhand.ui.switchRow
import com.yrfns.farhand.ui.tell
import com.yrfns.farhand.ui.wide

/** Everything a person could want changed. Safety isn't in here, because it isn't a choice. */
class SettingsActivity : FarhandActivity() {
    private lateinit var body: LinearLayout
    private var core: Settings? = null

    override fun onOpen() {
        body = page(getString(R.string.settings))
    }

    override fun onShow() = refresh()

    override fun onNode(event: NodeEvent) {
        if (event == NodeEvent.State) refresh()
    }

    private fun refresh() {
        core = holder.node?.let {
            try {
                it.settings
            } catch (_: CoreException) {
                null
            }
        }
        body.removeAllViews()
        val settings = core
        if (settings == null) {
            val state = holder.state
            body.card { row(getString(R.string.node_not_running), (state as? NodeHolder.State.Failed)?.reason) }
        } else {
            if (holder.node?.needsRestart == true) restartNote()
            network(settings)
        }
        app()
        viewing(settings)
        if (settings != null) {
            sharing(settings)
            body.card(getString(R.string.new_devices)) {
                row(getString(R.string.new_devices_help))
                rightsRows(settings.newDeviceRights) { rights -> put { copy(newDeviceRights = rights) } }
            }
            pairing(settings)
        }
    }

    private fun restartNote() = body.card {
        row(getString(R.string.needs_restart), getString(R.string.needs_restart_why))
        addView(button(getString(R.string.restart_now), main = true) { holder.restart() }, wide(top = 4))
    }

    /** Changes the core's settings. It checks them again, and its reason is shown if it refuses. */
    private fun put(change: Settings.() -> Settings) {
        val waited = holder.node?.needsRestart
        val done = holder.ask { node -> node.settings = node.settings.change() } != null
        // Only what the change touched is built anew, so that a switch keeps its movement.
        if (!done || holder.node?.needsRestart != waited) refresh()
        holder.refresh()
    }

    private fun putAndShow(change: Settings.() -> Settings) {
        put(change)
        refresh()
    }

    private fun network(now: Settings) = body.card(getString(R.string.this_phone)) {
        row(getString(R.string.device_name), now.deviceName) {
            askText(getString(R.string.device_name), null, now.deviceName) { text ->
                accept(checkName(text), R.string.bad_name) { name -> copy(deviceName = name) }
            }
        }
        switchRow(getString(R.string.discoverable), getString(R.string.discoverable_why), now.discoverable) {
            put { copy(discoverable = it) }
        }
        val relays = listOf(
            RelayMode.Off to getString(R.string.relay_off),
            RelayMode.Public to getString(R.string.relay_public),
            RelayMode.Own to getString(R.string.relay_own),
        )
        row(getString(R.string.relay), relays.first { it.first == now.relay }.second) {
            choose(getString(R.string.relay_title), relays, now.relay) { mode ->
                if (mode == RelayMode.Own) askRelays(now) else putAndShow { copy(relay = mode) }
            }
        }
        if (now.relay == RelayMode.Own) {
            row(getString(R.string.own_relays), now.ownRelays.joinToString("\n")) { askRelays(now) }
        }
        number(R.string.port, null, now.port, 1024..65535, "") { copy(port = it) }
    }

    private fun askRelays(now: Settings) {
        val type = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_VARIATION_URI
        askText(getString(R.string.own_relays), getString(R.string.own_relays_hint), now.ownRelays.joinToString("\n"), type) {
            accept(checkRelays(it), R.string.bad_relays) { relays -> copy(relay = RelayMode.Own, ownRelays = relays) }
        }
    }

    private fun app() {
        val prefs = app.prefs
        body.card(getString(R.string.this_app)) {
            switchRow(
                getString(R.string.stay_reachable), getString(R.string.stay_reachable_why), prefs.reachable,
                app::stayReachable,
            )
            helperReturn()
            switchRow(getString(R.string.lock_opening), getString(R.string.lock_opening_why), prefs.lockOpening) { on ->
                weaken(on) { prefs.lockOpening = on }
            }
            switchRow(getString(R.string.lock_connecting), null, prefs.lockConnecting) { on ->
                weaken(on) { prefs.lockConnecting = on }
            }
            val times = listOf(0, 30, 60, 300, 900).map { it to lockTime(it) }
            row(getString(R.string.lock_after), lockTime(prefs.lockAfterSeconds)) {
                choose(getString(R.string.lock_after), times, prefs.lockAfterSeconds) { seconds ->
                    weaken(seconds <= prefs.lockAfterSeconds) {
                        prefs.lockAfterSeconds = seconds
                        refresh()
                    }
                }
            }
        }
    }

    /** It takes a computer to turn it on, so the switch can only say how. */
    private fun LinearLayout.helperReturn() {
        val now = app.host.helperReturn()
        switchRow(getString(R.string.return_title), now.detail, now.on) { on ->
            refresh()
            if (on) {
                tell(getString(R.string.return_title), getString(R.string.return_how))
            } else {
                askYes(getString(R.string.return_title), getString(R.string.return_off), getString(R.string.turn_off)) {
                    app.host.endHelperReturn()
                    refresh()
                }
            }
        }
    }

    /** Whoever holds the phone now may not be who set the lock. */
    private fun weaken(stricter: Boolean, then: () -> Unit) {
        if (stricter || !app.lock.possible) return then()
        app.lock.ask(this, getString(R.string.lock_change)) { yes -> if (yes) then() else refresh() }
    }

    private fun lockTime(seconds: Int): String = when {
        seconds == 0 -> getString(R.string.at_once)
        seconds < 60 -> resources.getQuantityString(R.plurals.seconds, seconds, seconds)
        else -> resources.getQuantityString(R.plurals.minutes, seconds / 60, seconds / 60)
    }

    private fun viewing(now: Settings?) = body.card(getString(R.string.controlling)) {
        val prefs = app.prefs
        val modes = TouchMode.entries.map { it to touchModeName(it) }
        row(getString(R.string.touch_mode), "${touchModeName(prefs.touchMode)}. ${getString(R.string.touch_mode_why)}") {
            choose(getString(R.string.touch_mode), modes, prefs.touchMode) {
                prefs.touchMode = it
                refresh()
            }
        }
        val speeds = listOf(50, 75, 100, 125, 150, 200).map { it to getString(R.string.percent, it) }
        row(getString(R.string.pointer_speed), getString(R.string.percent, prefs.pointerSpeedPercent)) {
            choose(getString(R.string.pointer_speed), speeds, prefs.pointerSpeedPercent) {
                prefs.pointerSpeedPercent = it
                refresh()
            }
        }
        switchRow(getString(R.string.reverse_scroll), getString(R.string.reverse_scroll_why), prefs.reverseScroll) {
            prefs.reverseScroll = it
        }
        switchRow(getString(R.string.draw_pointer), getString(R.string.draw_pointer_why), prefs.drawPointer) {
            prefs.drawPointer = it
        }
        switchRow(getString(R.string.fit_to_phone), getString(R.string.fit_to_phone_why), prefs.fitToPhone) {
            prefs.fitToPhone = it
        }
        switchRow(getString(R.string.play_sound), null, prefs.sound) { prefs.sound = it }
        switchRow(getString(R.string.show_stats), getString(R.string.show_stats_why), prefs.showStats) {
            prefs.showStats = it
        }
        if (now != null) picture(now)
    }

    private fun LinearLayout.picture(now: Settings) {
        val rates = FRAME_RATES.map { it to getString(R.string.frames, it) }
        row(getString(R.string.max_fps), getString(R.string.frames, now.maxFps)) {
            choose(getString(R.string.max_fps), rates, now.maxFps) { putAndShow { copy(maxFps = it) } }
        }
        number(R.string.max_rate, R.string.max_rate_why, now.maxKbps / 1_000, 1..200, getString(R.string.mbps)) {
            copy(maxKbps = it * 1_000, minKbps = minKbps.coerceAtMost(it * 1_000))
        }
        number(R.string.min_rate, R.string.min_rate_why, now.minKbps, 100..now.maxKbps, getString(R.string.kbps)) {
            copy(minKbps = it)
        }
        val codecs = listOf(
            listOf(Codec.Hevc, Codec.H264) to getString(R.string.codec_hevc),
            listOf(Codec.H264, Codec.Hevc) to getString(R.string.codec_h264),
            listOf(Codec.H264) to getString(R.string.codec_h264_only),
        )
        row(getString(R.string.codec), codecs.firstOrNull { it.first == now.codecs }?.second ?: now.codecs.joinToString()) {
            choose(getString(R.string.codec), codecs, now.codecs) { putAndShow { copy(codecs = it) } }
        }
        number(R.string.in_flight, R.string.in_flight_why, now.framesInFlight, 1..8, "") { copy(framesInFlight = it) }
    }

    private fun sharing(now: Settings) = body.card(getString(R.string.clipboard)) {
        switchRow(getString(R.string.sync_clipboard), getString(R.string.sync_clipboard_why), now.syncClipboard) {
            put { copy(syncClipboard = it) }
        }
        number(R.string.clipboard_most, R.string.clipboard_most_why, now.clipboardMaxBytes / MEGABYTE, 1..64, getString(R.string.megabytes)) {
            copy(clipboardMaxBytes = it * MEGABYTE)
        }
    }

    private fun pairing(now: Settings) = body.card(getString(R.string.letting_in)) {
        val seconds = getString(R.string.seconds_unit)
        number(R.string.pairing_seconds, R.string.pairing_seconds_why, now.pairingSeconds, 30..600, seconds) { copy(pairingSeconds = it) }
        number(R.string.approval_seconds, R.string.approval_seconds_why, now.approvalSeconds, 10..120, seconds) { copy(approvalSeconds = it) }
    }

    private fun LinearLayout.number(
        title: Int,
        why: Int?,
        now: Int,
        range: IntRange,
        unit: String,
        change: Settings.(Int) -> Settings,
    ) {
        val value = "$now $unit".trim()
        row(getString(title), if (why == null) value else "$value. ${getString(why)}") {
            askText(getString(title), null, now.toString(), InputType.TYPE_CLASS_NUMBER) { text ->
                val number = checkNumber(text, range)
                if (number == null) getString(R.string.bad_number, range.first, range.last) else {
                    putAndShow { change(number) }
                    null
                }
            }
        }
    }

    private fun <T : Any> accept(value: T?, problem: Int, change: Settings.(T) -> Settings): CharSequence? {
        if (value == null) return getString(problem)
        putAndShow { change(value) }
        return null
    }

    private fun touchModeName(mode: TouchMode) = getString(
        when (mode) {
            TouchMode.Direct -> R.string.mode_direct
            TouchMode.Trackpad -> R.string.mode_trackpad
            TouchMode.Touch -> R.string.mode_touch
        },
    )

    companion object {
        val FRAME_RATES = listOf(30, 60, 90, 120)
        private const val MEGABYTE = 1024 * 1024
    }
}
