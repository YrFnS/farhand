package com.yrfns.farhand.viewer

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import com.yrfns.farhand.R
import com.yrfns.farhand.core.EndReason
import com.yrfns.farhand.ui.button
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label

/** Says over the picture why there is none, and what to do. */
@SuppressLint("ViewConstructor")
class Veil(context: Context) : LinearLayout(context) {
    class Choice(val name: Int, val act: () -> Unit)

    private var shown: String? = null

    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        setBackgroundColor(context.getColor(R.color.viewer_panel))
        setPaddingRelative(context.dp(24), context.dp(24), context.dp(24), context.dp(24))
        accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
        // What is under it isn't there to be touched.
        isClickable = true
        visibility = GONE
    }

    fun show(title: String, detail: String?, vararg choices: Choice) {
        visibility = VISIBLE
        if (shown == title + detail) return
        shown = title + detail
        removeAllViews()
        for ((text, size) in listOf(title to 20f, detail to 15f)) {
            if (text.isNullOrEmpty()) continue
            addView(
                context.label(text, size, R.color.viewer_text).apply {
                    textAlignment = TEXT_ALIGNMENT_CENTER
                    maxWidth = context.dp(480)
                },
                spaced(),
            )
        }
        for (choice in choices) {
            val button = context.button(context.getString(choice.name), press = choice.act)
            button.setTextColor(context.getColor(R.color.viewer_text))
            addView(button, spaced())
        }
    }

    fun hide() {
        visibility = GONE
        shown = null
    }

    private fun spaced() = LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = context.dp(12) }
}

fun Context.endText(reason: EndReason, name: String): String = when (reason) {
    EndReason.Closed -> getString(R.string.end_closed, name)
    EndReason.Stopped -> getString(R.string.end_stopped, name)
    EndReason.NotAllowed -> getString(R.string.end_not_allowed, name)
    EndReason.Unpaired -> getString(R.string.end_unpaired, name)
    EndReason.Version -> getString(R.string.end_version, name)
    EndReason.Failed -> getString(R.string.end_failed, name)
}
