package com.yrfns.farhand.ui

import android.view.ViewGroup
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Rights

/** A switch for each thing a paired device may do on this phone. */
fun ViewGroup.rightsRows(rights: Rights, change: (Rights) -> Unit) {
    var now = rights
    fun put(new: Rights) {
        now = new
        change(new)
    }
    fun text(id: Int) = context.getString(id)
    switchRow(text(R.string.right_view), text(R.string.right_view_why), now.view) { put(now.copy(view = it)) }
    switchRow(text(R.string.right_control), text(R.string.right_control_why), now.control) { put(now.copy(control = it)) }
    switchRow(text(R.string.right_clipboard), text(R.string.right_clipboard_why), now.clipboard) { put(now.copy(clipboard = it)) }
    switchRow(text(R.string.right_files), text(R.string.right_files_why), now.files) { put(now.copy(files = it)) }
    switchRow(text(R.string.right_unattended), text(R.string.right_unattended_why), now.unattended) { put(now.copy(unattended = it)) }
    switchRow(text(R.string.right_browse), text(R.string.right_browse_why), now.browse) { put(now.copy(browse = it)) }
}
