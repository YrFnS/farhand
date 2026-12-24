package com.yrfns.farhand.viewer

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.os.SystemClock
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import com.yrfns.farhand.R
import com.yrfns.farhand.core.Platform
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.input.Modifier
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.input.Usage
import com.yrfns.farhand.ui.TOUCH_DP
import com.yrfns.farhand.ui.dp
import com.yrfns.farhand.ui.label
import com.yrfns.farhand.ui.line

/** The keys a phone's keyboard lacks, in a row above it that can be pushed along. */
@SuppressLint("ViewConstructor")
class KeyRow(
    context: Context,
    private val keyboard: KeyboardInput,
    private val system: (SystemKey) -> Unit,
) : LinearLayout(context) {
    private val word = context.label("", 15f, R.color.viewer_text)
    private val keys = context.line()
    private val modifiers = mutableMapOf<Modifier, TextView>()
    private var host: Platform? = null

    init {
        orientation = VERTICAL
        // A thumb between two keys must not press what is under them over there.
        isClickable = true
        setBackgroundColor(context.getColor(R.color.viewer_panel))
        word.visibility = GONE
        word.setPaddingRelative(context.dp(12), context.dp(6), context.dp(12), 0)
        // The word is in whatever language it is in, not in the app's.
        word.textDirection = View.TEXT_DIRECTION_FIRST_STRONG
        addView(word, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        // The order of keys is that of a keyboard, which no language turns around.
        keys.layoutDirection = LAYOUT_DIRECTION_LTR
        val scroll = HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            layoutDirection = LAYOUT_DIRECTION_LTR
            addView(keys)
        }
        addView(scroll, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        keyboard.sticky.onChange = ::showModifiers
        fill()
    }

    /** What the phone's keyboard is still composing, which the other device hasn't got yet. */
    fun composing(text: String) {
        word.text = text
        word.visibility = if (text.isEmpty()) GONE else VISIBLE
    }

    fun host(platform: Platform) {
        if (platform == host) return
        host = platform
        fill()
    }

    private fun fill() {
        keys.removeAllViews()
        modifiers.clear()
        if (host == Platform.Android) {
            systemKey(R.string.key_back, SystemKey.Back)
            systemKey(R.string.key_home, SystemKey.Home)
            systemKey(R.string.key_recents, SystemKey.Recents)
            systemKey(R.string.key_power, SystemKey.Power)
            systemKey(R.string.key_notifications, SystemKey.Notifications)
            systemKey(R.string.key_volume_down, SystemKey.VolumeDown)
            systemKey(R.string.key_volume_up, SystemKey.VolumeUp)
        }
        key("Esc", Usage.ESCAPE)
        key("Tab", Usage.TAB)
        modifier("Ctrl", Modifier.Ctrl)
        modifier("Shift", Modifier.Shift)
        modifier("Alt", Modifier.Alt)
        modifier(if (host == Platform.Windows) "Win" else "Super", Modifier.Meta)
        key("←", Usage.LEFT, R.string.key_left)
        key("↑", Usage.UP, R.string.key_up)
        key("↓", Usage.DOWN, R.string.key_down)
        key("→", Usage.RIGHT, R.string.key_right)
        key("Del", Usage.DELETE)
        shortcut("Ctrl+C", 'c', Modifier.Ctrl)
        shortcut("Ctrl+V", 'v', Modifier.Ctrl)
        shortcut("Ctrl+X", 'x', Modifier.Ctrl)
        shortcut("Ctrl+Z", 'z', Modifier.Ctrl)
        shortcut("Ctrl+A", 'a', Modifier.Ctrl)
        pressable("Alt+Tab") { keyboard.press(Usage.TAB, Modifier.Alt) }
        if (host != Platform.Android) {
            pressable(if (host == Platform.Windows) "⊞" else "◆", context.getString(R.string.key_meta)) {
                keyboard.press(Usage.META)
            }
        }
        if (host != Platform.Android) systemKey(R.string.key_lock, SystemKey.Lock)
        if (host == Platform.Windows) systemKey(R.string.key_secure, SystemKey.SecureAttention)
        key("Home", Usage.HOME)
        key("End", Usage.END)
        key("PgUp", Usage.PAGE_UP)
        key("PgDn", Usage.PAGE_DOWN)
        for (number in 1..12) key("F$number", Usage.F1 + number - 1)
        key("PrtSc", Usage.PRINT_SCREEN)
        showModifiers()
    }

    private fun systemKey(name: Int, key: SystemKey) = pressable(context.getString(name)) { system(key) }

    private fun shortcut(name: String, letter: Char, with: Modifier) =
        pressable(name) { keyboard.press(Usage.letter(letter), with) }

    private fun modifier(name: String, modifier: Modifier) {
        modifiers[modifier] = pressable(name) { keyboard.sticky.tap(modifier, SystemClock.uptimeMillis()) }
    }

    private fun pressable(name: String, spoken: String = name, press: () -> Unit): TextView {
        val cap = cap(name, spoken)
        cap.setOnClickListener {
            cap.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            press()
        }
        return cap
    }

    /** A key that goes on while it is held, like the real one. */
    @SuppressLint("ClickableViewAccessibility") // It has a click listener for those who don't touch.
    private fun key(name: String, usage: Int, spoken: Int? = null) {
        val cap = pressable(name, spoken?.let(context::getString) ?: name) { keyboard.press(usage) }
        var repeated = false
        val again = object : Runnable {
            override fun run() {
                repeated = true
                keyboard.press(usage)
                cap.postDelayed(this, REPEAT_MILLIS)
            }
        }
        cap.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    repeated = false
                    cap.postDelayed(again, ViewConfiguration.getLongPressTimeout().toLong())
                }
                // Cancel also comes when the row is pushed along.
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> cap.removeCallbacks(again)
            }
            // The click of a key that went on would be one too many.
            repeated && event.actionMasked == MotionEvent.ACTION_UP
        }
        // Removed with the row, so that a key doesn't go on for ever.
        cap.addOnAttachStateChangeListener(object : OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(view: View) = Unit
            override fun onViewDetachedFromWindow(view: View) {
                view.removeCallbacks(again)
            }
        })
    }

    private fun cap(name: String, spoken: String): TextView {
        val cap = context.label(name, 15f, R.color.viewer_text, bold = true).apply {
            gravity = Gravity.CENTER
            textAlignment = TEXT_ALIGNMENT_GRAVITY
            contentDescription = spoken
            // The focus stays with the keyboard's view.
            isFocusable = false
            minWidth = context.dp(TOUCH_DP)
            minHeight = context.dp(TOUCH_DP - 8)
            setPaddingRelative(context.dp(12), 0, context.dp(12), 0)
        }
        colour(cap, R.color.viewer_key)
        // The gap belongs to the key, so that a thumb needn't be exact.
        keys.addView(cap, LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
            val gap = context.dp(4)
            setMargins(gap, gap, 0, gap)
        })
        return cap
    }

    private fun showModifiers() {
        for ((modifier, cap) in modifiers) {
            val state = keyboard.sticky.state(modifier)
            colour(
                cap,
                when (state) {
                    StickyKeys.State.Off -> R.color.viewer_key
                    StickyKeys.State.Once -> R.color.viewer_on
                    StickyKeys.State.Locked -> R.color.viewer_locked
                },
            )
            cap.setTextColor(if (state == StickyKeys.State.Locked) DARK else context.getColor(R.color.viewer_text))
            cap.stateDescription = context.getString(
                when (state) {
                    StickyKeys.State.Off -> R.string.modifier_off
                    StickyKeys.State.Once -> R.string.modifier_once
                    StickyKeys.State.Locked -> R.string.modifier_locked
                },
            )
        }
    }

    private fun colour(cap: TextView, color: Int) {
        cap.background = GradientDrawable().apply {
            cornerRadius = context.dp(8).toFloat()
            setColor(context.getColor(color))
        }
    }

    private companion object {
        const val REPEAT_MILLIS = 45L
        /** The panel's own colour, on yellow. */
        const val DARK = 0xFF101A1D.toInt()
    }
}
