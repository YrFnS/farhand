package com.yrfns.farhand.ui

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.widget.EditText
import android.widget.FrameLayout
import com.yrfns.farhand.R

/** Asks for a line of text. `check` returns why it can't be used, or null after using it. */
fun Activity.askText(
    title: CharSequence,
    hint: CharSequence?,
    now: String,
    type: Int = InputType.TYPE_CLASS_TEXT,
    check: (String) -> CharSequence?,
) {
    val field = EditText(this).apply {
        inputType = type
        setText(now)
        setSelection(text.length)
        this.hint = hint
        contentDescription = title
    }
    val frame = FrameLayout(this).apply {
        setPaddingRelative(dp(20), dp(8), dp(20), 0)
        addView(field)
    }
    val dialog = AlertDialog.Builder(this).setTitle(title).setView(frame)
        .setPositiveButton(R.string.save, null)
        .setNegativeButton(R.string.cancel, null)
        .create()
    dialog.setOnShowListener {
        // The dialog's own listener would close it even when the text is no good.
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val problem = check(field.text.toString())
            if (problem == null) dialog.dismiss() else field.error = problem
        }
    }
    dialog.show()
}

fun Activity.askYes(title: CharSequence, text: CharSequence, yes: CharSequence, act: () -> Unit) {
    AlertDialog.Builder(this).setTitle(title).setMessage(text)
        .setPositiveButton(yes) { _, _ -> act() }
        .setNegativeButton(R.string.cancel, null)
        .show()
}

fun <T> Activity.choose(title: CharSequence, options: List<Pair<T, String>>, now: T?, pick: (T) -> Unit) {
    val names = options.map { it.second }.toTypedArray()
    AlertDialog.Builder(this).setTitle(title)
        .setSingleChoiceItems(names, options.indexOfFirst { it.first == now }) { dialog, index ->
            dialog.dismiss()
            pick(options[index].first)
        }
        .setNegativeButton(R.string.cancel, null)
        .show()
}

fun Activity.tell(title: CharSequence, text: CharSequence) {
    if (isFinishing) return
    AlertDialog.Builder(this).setTitle(title).setMessage(text).setPositiveButton(R.string.ok, null).show()
}
