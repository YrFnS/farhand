package com.yrfns.farhand.ui

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.Switch
import android.widget.TextView
import com.yrfns.farhand.R

// The few kinds of views the app's own screens are made of. Built in code: a screen here is a
// list of rows that depends on what is there, and this keeps each one in a single file.

/** The least that a finger hits without looking. */
const val TOUCH_DP = 48

fun Context.dp(value: Int): Int = Math.round(value * resources.displayMetrics.density)

fun Context.label(
    text: CharSequence,
    size: Float = 16f,
    color: Int = R.color.ink,
    bold: Boolean = false,
): TextView = TextView(this).apply {
    this.text = text
    textSize = size
    setTextColor(getColor(color))
    if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    textAlignment = View.TEXT_ALIGNMENT_VIEW_START
}

fun Context.column(): LinearLayout = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

fun Context.line(): LinearLayout = LinearLayout(this).apply {
    orientation = LinearLayout.HORIZONTAL
    gravity = Gravity.CENTER_VERTICAL
}

/** A titled group of rows. */
fun ViewGroup.card(title: String? = null, fill: LinearLayout.() -> Unit): LinearLayout {
    if (title != null) {
        addView(
            context.label(title, 14f, R.color.accent, bold = true).apply { isAccessibilityHeading = true },
            wide(top = 20, start = 4),
        )
    }
    val card = context.column().apply {
        background = GradientDrawable().apply {
            setColor(context.getColor(R.color.card))
            cornerRadius = context.dp(16).toFloat()
        }
        clipToOutline = true
        setPaddingRelative(context.dp(16), context.dp(8), context.dp(16), context.dp(8))
        fill()
    }
    addView(card, wide(top = 8))
    return card
}

/** A title and a line below it, which can be pressed when `press` is given. */
fun ViewGroup.row(title: CharSequence, detail: CharSequence? = null, press: (() -> Unit)? = null): LinearLayout {
    val row = context.line()
    val words = context.column().apply {
        addView(context.label(title))
        if (!detail.isNullOrEmpty()) addView(context.label(detail, 14f, R.color.ink_soft))
    }
    row.minimumHeight = context.dp(TOUCH_DP)
    row.setPaddingRelative(0, context.dp(8), 0, context.dp(8))
    row.addView(words, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    if (press != null) row.pressable(press)
    addView(row, wide())
    return row
}

fun ViewGroup.switchRow(
    title: CharSequence,
    detail: CharSequence?,
    on: Boolean,
    change: (Boolean) -> Unit,
): Switch {
    val row = row(title, detail)
    val switch = Switch(context).apply {
        isChecked = on
        contentDescription = title
        minimumHeight = context.dp(TOUCH_DP)
        setOnCheckedChangeListener { _, now -> change(now) }
    }
    row.addView(switch, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = context.dp(12) })
    row.pressable { switch.toggle() }
    // The switch says it all; the row only makes it larger to hit.
    row.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    return switch
}

/** Sets a switch without telling its listener's owner anything new. */
fun Switch.show(on: Boolean, change: (Boolean) -> Unit) {
    setOnCheckedChangeListener(null)
    isChecked = on
    setOnCheckedChangeListener { _, now -> change(now) }
}

fun Context.button(text: CharSequence, main: Boolean = false, press: () -> Unit): Button = Button(this).apply {
    this.text = text
    isAllCaps = false
    textSize = 16f
    stateListAnimator = null
    minimumHeight = context.dp(TOUCH_DP)
    minHeight = context.dp(TOUCH_DP)
    setPaddingRelative(context.dp(20), context.dp(10), context.dp(20), context.dp(10))
    setTextColor(getColor(if (main) R.color.on_accent else R.color.accent))
    val shape = GradientDrawable().apply {
        cornerRadius = context.dp(24).toFloat()
        if (main) setColor(getColor(R.color.accent)) else setStroke(context.dp(1), getColor(R.color.line))
    }
    val mask = GradientDrawable().apply {
        cornerRadius = context.dp(24).toFloat()
        setColor(-1)
    }
    background = RippleDrawable(ColorStateList.valueOf(getColor(R.color.line)), shape, mask)
    setOnClickListener { press() }
}

fun Context.iconButton(icon: Int, name: CharSequence, press: () -> Unit): ImageButton = ImageButton(this).apply {
    setImageResource(icon)
    imageTintList = ColorStateList.valueOf(getColor(R.color.ink))
    contentDescription = name
    tooltipText = name
    background = ripple()
    minimumWidth = context.dp(TOUCH_DP)
    minimumHeight = context.dp(TOUCH_DP)
    setOnClickListener { press() }
}

fun View.pressable(press: () -> Unit) {
    isFocusable = true
    background = context.ripple()
    setOnClickListener { press() }
}

private fun Context.ripple() = RippleDrawable(ColorStateList.valueOf(getColor(R.color.line)), null, null)

fun View.wide(top: Int = 0, start: Int = 0) = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
    topMargin = context.dp(top)
    marginStart = context.dp(start)
}
