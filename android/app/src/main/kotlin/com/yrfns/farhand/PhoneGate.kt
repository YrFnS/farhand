package com.yrfns.farhand

import android.content.Context
import android.content.Intent
import com.yrfns.farhand.core.ClipboardContent
import com.yrfns.farhand.host.ClipboardReading
import com.yrfns.farhand.host.HostNotice
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.HostSetup
import com.yrfns.farhand.host.HostStart
import com.yrfns.farhand.host.HostStep
import com.yrfns.farhand.host.PhoneBackend
import com.yrfns.farhand.host.TouchService
import com.yrfns.farhand.host.Way

/** Joins the app to the part that lets this phone be controlled. */
class PhoneGate(private val context: Context) : HostGate {
    private val phone = PhoneBackend(context)
    override val backend get() = phone

    override fun routes(): List<HostGate.Route> {
        val status = phone.status
        fun way(name: Int, way: Way) = HostGate.Route(
            context.getString(name),
            context.getString(
                when (way) {
                    Way.Helper -> R.string.way_helper
                    Way.App -> R.string.way_app
                    Way.None -> R.string.way_none
                },
            ),
            way != Way.None,
        )
        val reading = when (status.clipboard) {
            ClipboardReading.Always -> R.string.copies_always
            ClipboardReading.AfterCopyButton -> R.string.copies_button
            ClipboardReading.WhileOpen -> R.string.copies_open
        }
        return listOf(
            way(R.string.route_screen, status.screen),
            way(R.string.route_touch, status.touch),
            way(R.string.route_sound, status.sound),
            HostGate.Route(context.getString(R.string.clipboard), context.getString(reading), true),
        )
    }

    /** The app asks for notifications itself, also when nobody is to control this phone. */
    override fun missing() = HostSetup.missing(context, phone.status)
        .filter { it.kind != HostStep.Kind.Notifications }
        .map { HostGate.Step(context.getString(it.title), context.getString(it.why), it.permission, it.intent) }

    override fun problem() = HostReport.last
    override fun report() = phone.report()

    override fun watch(changed: () -> Unit) = phone.listen { changed() }

    override fun controlledBy(names: List<String>, stop: () -> Unit) {
        HostNotice.onStop = stop
        if (names.isEmpty()) HostNotice.hide() else HostNotice.show(context, names.joinToString())
    }

    override fun stayReachable(on: Boolean) = HostStart.setAtBoot(context, on)
    override fun inFront() = phone.appOpened()
    override fun readClipboard(done: (ClipboardContent?) -> Unit) = phone.readClipboard(done)

    override fun open(intent: Intent) {
        // Android lets an app that isn't open show a window only from an accessibility service.
        (TouchService.running ?: context).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
