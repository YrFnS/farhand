package com.yrfns.farhand.viewer

import com.yrfns.farhand.R
import com.yrfns.farhand.core.PowerAct
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.ui.FarhandActivity
import com.yrfns.farhand.ui.askYes
import com.yrfns.farhand.ui.choose

// What the viewer asks of the other device as a whole.

/** The files are picked over there, in a window that shows in the picture. */
internal fun FarhandActivity.getFiles(link: ViewerLink, device: String) {
    val other = holder.device(device)
    if (other?.rights?.files != true) {
        return notice(getString(R.string.get_files_not_allowed, other?.name ?: getString(R.string.unknown_device)))
    }
    link.pickFiles()
    notice(getString(R.string.get_files_help))
}

internal fun FarhandActivity.choosePower(link: ViewerLink, name: String) {
    val options = listOf(
        null to getString(R.string.key_lock),
        PowerAct.Sleep to getString(R.string.power_sleep),
        PowerAct.Restart to getString(R.string.power_restart),
    )
    // With none of them marked: they are things to do, not states.
    choose(name, options.map { it to it.second }, null) { (act, what) ->
        if (act == null) return@choose link.input { system(SystemKey.Lock) }
        val why = if (act == PowerAct.Sleep) R.string.power_sleep_why else R.string.power_restart_why
        askYes(getString(R.string.power_sure, what, name), getString(why), what) { link.power(act) }
    }
}

/** It is tried again and again meanwhile, so it shows as soon as it is awake. */
internal fun FarhandActivity.wake(device: String, name: String) {
    if (holder.ask { it.wake(device) } != null) notice(getString(R.string.waking, name))
}
