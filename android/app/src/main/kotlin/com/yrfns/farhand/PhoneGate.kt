package com.yrfns.farhand

import android.content.Context
import android.content.Intent
import com.yrfns.farhand.core.ClipboardContent
import com.yrfns.farhand.helper.HelperReturn
import com.yrfns.farhand.helper.Outcome
import com.yrfns.farhand.host.ClipboardReading
import com.yrfns.farhand.host.HostNotice
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.HostSetup
import com.yrfns.farhand.host.HostStart
import com.yrfns.farhand.host.HostStep
import com.yrfns.farhand.host.Level
import com.yrfns.farhand.host.PhoneBackend
import com.yrfns.farhand.host.TouchService
import com.yrfns.farhand.host.Way

/** Joins the app to the part that lets this phone be controlled. */
class PhoneGate(private val context: Context) : HostGate {
    private val phone = PhoneBackend(context)
    override val backend get() = phone

    override fun level(): HostGate.Route {
        val level = phone.status.level
        val (name, detail) = when (level) {
            Level.Off -> R.string.level_off to R.string.level_off_why
            Level.Basic -> R.string.level_basic to R.string.level_basic_why
            Level.Full -> R.string.level_full to R.string.level_full_why
        }
        return HostGate.Route(context.getString(name), context.getString(detail), level != Level.Off)
    }

    override fun routes(): List<HostGate.Route> {
        val status = phone.status
        val steps = HostSetup.missing(context, status)
        fun way(name: Int, way: Way, kind: HostStep.Kind, none: Int) = HostGate.Route(
            context.getString(name),
            context.getString(
                when (way) {
                    Way.Helper -> R.string.way_helper
                    Way.App -> R.string.way_app
                    Way.None -> none
                },
            ),
            way != Way.None,
            steps.find { it.kind == kind && way == Way.None }?.let(::shown),
        )
        val reading = when (status.clipboard) {
            ClipboardReading.Always -> R.string.copies_always
            ClipboardReading.AfterCopyButton -> R.string.copies_button
            ClipboardReading.WhileOpen -> R.string.copies_open
        }
        return listOf(
            way(R.string.route_screen, status.screen, HostStep.Kind.Notifications, R.string.way_none),
            way(R.string.route_touch, status.touch, HostStep.Kind.Touch, R.string.way_no_touch),
            way(R.string.route_sound, status.sound, HostStep.Kind.Sound, R.string.way_no_sound),
            HostGate.Route(context.getString(R.string.clipboard), context.getString(reading), true),
        )
    }

    /** The app asks for notifications itself, also when nobody is to control this phone. */
    override fun missing() = HostSetup.missing(context, phone.status)
        .filter { it.kind != HostStep.Kind.Notifications }
        .map(::shown)

    override fun lacks() = HostSetup.missing(context, phone.status)
        .filter { !it.full }
        .sortedByDescending { it.needed }
        .map { context.getString(it.title) }

    private fun shown(step: HostStep) =
        HostGate.Step(context.getString(step.title), context.getString(step.why), step.permission, step.intent, step.full)

    override fun problem() = HostReport.last
    override fun report() = phone.report()

    override fun watch(changed: () -> Unit) = phone.listen { changed() }

    override fun controlledBy(names: List<String>, stop: () -> Unit) {
        HostNotice.onStop = stop
        if (names.isEmpty()) HostNotice.hide() else HostNotice.show(context, names.joinToString(context.getString(R.string.comma)))
    }

    override fun stayReachable(on: Boolean) = HostStart.setAtBoot(context, on)

    override fun helperReturn(): HostGate.Toggle {
        val returns = HelperReturn.of(context)
        val last = when (returns.outcome) {
            Outcome.Never -> null
            Outcome.Waiting -> R.string.return_waiting
            Outcome.Started -> R.string.return_started
            Outcome.WifiNotAllowed -> R.string.return_wifi
            Outcome.DebuggingOff -> R.string.return_debugging
            Outcome.KeyRefused, Outcome.NoRight, Outcome.NoScript -> R.string.return_again
            Outcome.Failed -> R.string.return_failed
        }.takeIf { returns.on }
        val lines = listOfNotNull(R.string.return_why, last)
        return HostGate.Toggle(returns.on, lines.joinToString("\n") { context.getString(it) })
    }

    override fun endHelperReturn() = HelperReturn.of(context).forget()
    override fun inFront() = phone.appOpened()
    override fun readClipboard(done: (ClipboardContent?) -> Unit) = phone.readClipboard(done)

    override fun open(intent: Intent) {
        // Android lets an app that isn't open show a window only from an accessibility service.
        (TouchService.running ?: context).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
