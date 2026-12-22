package com.yrfns.farhand.ui

import android.app.AlertDialog
import android.text.InputType
import android.widget.EditText
import android.widget.FrameLayout
import com.yrfns.farhand.R

/** Asks for a line of text. `check` returns why it can't be used, or null after using it. */
fun FarhandActivity.askText(
    title: CharSequence,
    hint: CharSequence?,
    now: String,
    type: Int = InputType.TYPE_CLASS_TEXT,
    yes: Int = R.string.save,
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
        .setPositiveButton(yes, null)
        .setNegativeButton(R.string.cancel, null)
        .create()
    dialog.setOnShowListener {
        // The dialog's own listener would close it even when the text is no good.
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val problem = check(field.text.toString())
            if (problem == null) dialog.dismiss() else field.error = problem
        }
    }
    present(dialog)
}

fun FarhandActivity.askYes(title: CharSequence, text: CharSequence, yes: CharSequence, act: () -> Unit) {
    present(
        AlertDialog.Builder(this).setTitle(title).setMessage(text)
            .setPositiveButton(yes) { _, _ -> act() }
            .setNegativeButton(R.string.cancel, null)
            .create(),
    )
}

fun <T> FarhandActivity.choose(title: CharSequence, options: List<Pair<T, String>>, now: T?, pick: (T) -> Unit) {
    val names = options.map { it.second }.toTypedArray()
    present(
        AlertDialog.Builder(this).setTitle(title)
            .setSingleChoiceItems(names, options.indexOfFirst { it.first == now }) { dialog, index ->
                dialog.dismiss()
                pick(options[index].first)
            }
            .setNegativeButton(R.string.cancel, null)
            .create(),
    )
}

fun FarhandActivity.tell(title: CharSequence, text: CharSequence) {
    present(
        AlertDialog.Builder(this).setTitle(title).setMessage(text).setPositiveButton(R.string.ok, null).create(),
    )
}
