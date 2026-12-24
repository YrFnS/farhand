package com.yrfns.farhand.files

import com.yrfns.farhand.R
import com.yrfns.farhand.core.CoreException
import com.yrfns.farhand.ui.FarhandActivity
import kotlin.concurrent.thread

/**
 * Puts what is on this phone's clipboard on another device's, with or without a session, and says
 * whether it got there.
 */
internal fun FarhandActivity.sendClipboard(device: String) {
    val node = holder.node ?: return notice(getString(R.string.node_starting))
    app.host.readClipboard { content ->
        if (content == null) return@readClipboard notice(getString(R.string.clipboard_empty))
        thread(name = "clipboard") {
            val said = try {
                node.sendClipboard(device, content)
                getString(R.string.clipboard_sent)
            } catch (e: CoreException) {
                e.message.orEmpty()
            }
            // Also after this screen has gone, as it may have taken a while.
            runOnUiThread { notice(said) }
        }
    }
}
