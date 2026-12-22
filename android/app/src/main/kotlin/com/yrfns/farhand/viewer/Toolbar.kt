package com.yrfns.farhand.viewer

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import com.yrfns.farhand.R
import com.yrfns.farhand.ui.TOUCH_DP
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.line
import kotlin.math.abs

/**
 * The viewer's buttons, behind a small handle at the top. It goes by itself. The handle can be
 * pushed along the edge, away from what it covers.
 */
@SuppressLint("ViewConstructor")
class Toolbar(context: Context, private val opened: () -> Unit) : FrameLayout(context) {
    class Button(val view: LinearLayout, val icon: ImageView, val name: android.widget.TextView)

    private val buttons = context.line()
    private val panel = HorizontalScrollView(context)
    private val handle = ImageView(context)
    private val hide = Runnable { close() }

    val isOpen get() = panel.visibility == VISIBLE

    init {
        panel.apply {
            background = GradientDrawable().apply {
                setColor(context.getColor(R.color.viewer_panel))
                cornerRadius = context.dp(20).toFloat()
            }
            isHorizontalScrollBarEnabled = false
            visibility = GONE
            addView(buttons)
        }
        addView(panel, LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply {
            topMargin = context.dp(8)
            marginStart = context.dp(8)
            marginEnd = context.dp(8)
        })
        handle.apply {
            setImageResource(R.drawable.ic_handle)
            imageTintList = ColorStateList.valueOf(context.getColor(R.color.viewer_text))
            contentDescription = context.getString(R.string.open_toolbar)
            isFocusable = false
            alpha = 0.55f
            background = GradientDrawable().apply {
                setColor(context.getColor(R.color.viewer_panel))
                val round = context.dp(14).toFloat()
                cornerRadii = floatArrayOf(0f, 0f, 0f, 0f, round, round, round, round)
            }
            setPadding(context.dp(12), 0, context.dp(12), context.dp(6))
            setOnClickListener { open() }
            setOnTouchListener(Push())
        }
        addView(handle, LayoutParams(context.dp(TOUCH_DP + 8), context.dp(28), Gravity.TOP or Gravity.CENTER_HORIZONTAL))
    }

    fun add(icon: Int, name: Int, press: () -> Unit): Button {
        val picture = ImageView(context).apply {
            setImageResource(icon)
            imageTintList = ColorStateList.valueOf(context.getColor(R.color.viewer_text))
        }
        val text = context.label(context.getString(name), 12f, R.color.viewer_text)
        val view = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            minimumWidth = context.dp(64)
            minimumHeight = context.dp(TOUCH_DP + 12)
            setPaddingRelative(context.dp(8), context.dp(8), context.dp(8), context.dp(8))
            isFocusable = false
            contentDescription = context.getString(name)
            addView(picture, LinearLayout.LayoutParams(context.dp(24), context.dp(24)))
            addView(text, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
            setOnClickListener {
                stay()
                press()
            }
        }
        buttons.addView(view, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        return Button(view, picture, text)
    }

    fun open() {
        panel.visibility = VISIBLE
        handle.visibility = GONE
        stay()
        opened()
    }

    fun close() {
        removeCallbacks(hide)
        panel.visibility = GONE
        handle.visibility = VISIBLE
    }

    /** Someone who has it read out needs longer than any timer. */
    private fun stay() {
        removeCallbacks(hide)
        val manager = context.getSystemService(android.view.accessibility.AccessibilityManager::class.java)
        if (!manager.isTouchExplorationEnabled) postDelayed(hide, OPEN_MILLIS)
    }

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
        if (isOpen) stay()
        return false
    }

    /** Only the panel and the handle take touches. The rest belongs to the picture. */
    private inner class Push : OnTouchListener {
        private val slop = ViewConfiguration.get(context).scaledTouchSlop
        private var from = 0f
        private var start = 0f
        private var pushed = false

        @SuppressLint("ClickableViewAccessibility") // A press still is a click, below.
        override fun onTouch(view: View, event: MotionEvent): Boolean {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    from = event.rawX
                    start = view.translationX
                    pushed = false
                }
                MotionEvent.ACTION_MOVE -> {
                    val gone = event.rawX - from
                    if (abs(gone) > slop) pushed = true
                    val most = (width - view.width) / 2f
                    if (pushed) view.translationX = (start + gone).coerceIn(-most, most)
                }
                MotionEvent.ACTION_UP -> if (!pushed) view.performClick()
            }
            return true
        }
    }

    private companion object {
        const val OPEN_MILLIS = 5_000L
    }
}
