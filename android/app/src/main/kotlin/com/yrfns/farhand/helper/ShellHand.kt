/*
 * The order of a mouse button's events follows scrcpy's Controller:
 * Copyright (C) 2018 Genymobile
 * Copyright (C) 2018-2026 Romain Vimont
 * Licensed under the Apache License, Version 2.0. See NOTICE.
 */
package com.yrfns.farhand.helper

import android.content.Context
import android.hardware.input.InputManager
import android.os.PowerManager
import android.os.SystemClock
import android.view.InputDevice
import android.view.InputEvent
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.MotionEvent
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.KeyStroke
import com.yrfns.farhand.host.Keys
import com.yrfns.farhand.host.Size
import java.io.IOException
import java.lang.reflect.InvocationTargetException

/** Real touches and keys, for one connection of the app. */
internal class ShellHand(private val clipboard: ShellClipboard) {
    private val fingers = FingerSet()
    private val keys = Keys()
    private var size = ShellScreen.geometry().size
    private var downAt = 0L
    private var middleDown = false

    fun serve(wire: Wire) = MediaServer.guarded(wire) {
        mayTouch()
        wire.send(Kind.Ready)
        try {
            while (true) take(wire.receive())
        } finally {
            release()
        }
    }

    private fun take(message: Message) = message.reader().run {
        when (message.kind) {
            Kind.Finger -> {
                val id = readUnsignedShort()
                val phase = TouchPhase.entries.getOrNull(readUnsignedByte()) ?: throw IOException("an unknown touch")
                if (phase == TouchPhase.Down) look()
                fingers.touch(id, phase, readFloat() on size.width, readFloat() on size.height)?.let(::touch)
            }
            Kind.Hover -> {
                look()
                mouse(MotionEvent.ACTION_HOVER_MOVE, readFloat() on size.width, readFloat() on size.height)
            }
            Kind.Middle -> middle(readBoolean(), readFloat() on size.width, readFloat() on size.height)
            Kind.Wheel -> {
                look()
                val x = readFloat() on size.width
                val y = readFloat() on size.height
                // Android counts up as positive here.
                mouse(MotionEvent.ACTION_SCROLL, x, y, right = readFloat(), up = -readFloat())
            }
            Kind.Key -> keys.press(readInt(), readBoolean(), SystemClock.uptimeMillis())?.let(::key)
            Kind.Text -> readText()?.let(::type)
            Kind.System -> SystemKey.entries.getOrNull(readUnsignedByte())?.let(::system)
            Kind.Release -> release()
            else -> throw IOException("a ${message.kind.name} message on the input channel")
        }
        Unit
    }

    private fun release() {
        fingers.cancel()?.let(::touch)
        keys.releaseAll().forEach(::key)
        if (middleDown) middle(false, 0f, 0f)
    }

    private fun look() {
        size = ShellScreen.geometry().size
    }

    private infix fun Float.on(size: Int): Float =
        if (isNaN()) 0f else (this * size).coerceIn(0f, size - 1f)

    private fun touch(event: FingerSet.Event) {
        val now = SystemClock.uptimeMillis()
        if (event.firstDown) downAt = now
        val lifts = event.action == MotionEvent.ACTION_UP
        send(
            now,
            event.action,
            InputDevice.SOURCE_TOUCHSCREEN,
            event.fingers.map { properties(it.pointer, MotionEvent.TOOL_TYPE_FINGER) },
            event.fingers.map { coordinates(it.x, it.y, if (lifts) 0f else 1f) },
        )
    }

    private fun mouse(
        action: Int,
        x: Float,
        y: Float,
        right: Float = 0f,
        up: Float = 0f,
        buttons: Int = 0,
        changed: Int = 0,
    ) {
        val place = coordinates(x, y, if (buttons == 0) 0f else 1f).apply {
            setAxisValue(MotionEvent.AXIS_HSCROLL, right)
            setAxisValue(MotionEvent.AXIS_VSCROLL, up)
        }
        val pointer = listOf(properties(0, MotionEvent.TOOL_TYPE_MOUSE))
        send(SystemClock.uptimeMillis(), action, InputDevice.SOURCE_MOUSE, pointer, listOf(place), buttons, changed)
    }

    /** Apps want to hear of the button itself too, and Chrome does nothing without it. */
    private fun middle(down: Boolean, x: Float, y: Float) {
        if (down == middleDown) return
        middleDown = down
        val button = MotionEvent.BUTTON_TERTIARY
        if (down) {
            look()
            downAt = SystemClock.uptimeMillis()
            mouse(MotionEvent.ACTION_DOWN, x, y, buttons = button)
            mouse(MotionEvent.ACTION_BUTTON_PRESS, x, y, buttons = button, changed = button)
        } else {
            mouse(MotionEvent.ACTION_BUTTON_RELEASE, x, y, changed = button)
            mouse(MotionEvent.ACTION_UP, x, y)
        }
    }

    private fun send(
        now: Long,
        action: Int,
        source: Int,
        pointers: List<MotionEvent.PointerProperties>,
        places: List<MotionEvent.PointerCoords>,
        buttons: Int = 0,
        changed: Int = 0,
    ) {
        val event = MotionEvent.obtain(
            downAt.takeIf { it > 0 } ?: now, now, action, pointers.size, pointers.toTypedArray(),
            places.toTypedArray(), 0, buttons, 1f, 1f, 0, 0, source, 0,
        )
        if (changed != 0) setActionButton.invoke(event, changed)
        inject(event)
        event.recycle()
    }

    private fun properties(pointer: Int, tool: Int) = MotionEvent.PointerProperties().apply {
        id = pointer
        toolType = tool
    }

    private fun coordinates(atX: Float, atY: Float, force: Float) = MotionEvent.PointerCoords().apply {
        x = atX
        y = atY
        pressure = force
        size = 1f
    }

    private fun key(stroke: KeyStroke) {
        val action = if (stroke.down) KeyEvent.ACTION_DOWN else KeyEvent.ACTION_UP
        val now = SystemClock.uptimeMillis()
        inject(
            KeyEvent(
                stroke.downAt, now, action, stroke.keyCode, stroke.repeat, stroke.meta,
                KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD,
            ),
        )
    }

    private fun press(code: Int) {
        val now = SystemClock.uptimeMillis()
        key(KeyStroke(code, true, 0, 0, now))
        key(KeyStroke(code, false, 0, 0, now))
    }

    /** By keys where a keyboard has them, and through the clipboard for all other text. */
    private fun type(text: String) {
        val events = if (text.length <= MOST_KEYS) typed.getEvents(text.toCharArray()) else null
        if (events != null) events.forEach(::inject) else clipboard.paste(text) { press(KeyEvent.KEYCODE_PASTE) }
    }

    private fun system(key: SystemKey) {
        when (key) {
            SystemKey.Back -> press(KeyEvent.KEYCODE_BACK)
            SystemKey.Home -> press(KeyEvent.KEYCODE_HOME)
            SystemKey.Recents -> press(KeyEvent.KEYCODE_APP_SWITCH)
            SystemKey.Notifications -> statusBar("expand-notifications")
            SystemKey.QuickSettings -> statusBar("expand-settings")
            SystemKey.Power -> press(KeyEvent.KEYCODE_POWER)
            SystemKey.Wake -> press(KeyEvent.KEYCODE_WAKEUP)
            SystemKey.Lock -> if (isOn()) press(KeyEvent.KEYCODE_POWER)
            SystemKey.VolumeUp -> press(KeyEvent.KEYCODE_VOLUME_UP)
            SystemKey.VolumeDown -> press(KeyEvent.KEYCODE_VOLUME_DOWN)
            SystemKey.Mute -> press(KeyEvent.KEYCODE_VOLUME_MUTE)
            SystemKey.SecureAttention -> Unit
        }
    }

    /** The same command ADB has, because the way inside differs between makers. */
    private fun statusBar(what: String) {
        val command = ProcessBuilder("cmd", "statusbar", what).redirectErrorStream(true).start()
        // It takes a moment, and the next touch shouldn't wait for it.
        Thread({
            command.inputStream.readBytes()
            command.waitFor()
        }, "farhand-bar").start()
    }

    companion object {
        /** More text than this comes faster in one piece. */
        private const val MOST_KEYS = 64

        /** `InputManager.INJECT_INPUT_EVENT_MODE_ASYNC` */
        private const val WITHOUT_WAITING = 0

        private val typed: KeyCharacterMap = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD)
        private val setActionButton = MotionEvent::class.java.getMethod("setActionButton", Int::class.java)

        /** The public class with a hidden method: it stayed in place while what is below it moved. */
        private val manager = checkNotNull(ShellContext.getSystemService(Context.INPUT_SERVICE)) as InputManager
        private val injectEvent =
            InputManager::class.java.getMethod("injectInputEvent", InputEvent::class.java, Int::class.java)

        private fun inject(event: InputEvent) {
            try {
                injectEvent.invoke(manager, event, WITHOUT_WAITING)
            } catch (e: InvocationTargetException) {
                if (e.cause !is SecurityException) throw IllegalStateException("Android refused an event", e.cause)
                throw BackendException(
                    BackendException.Kind.NotAllowed,
                    "This phone lets ADB look but not touch. In its developer options turn on " +
                        "\"USB debugging (Security settings)\", restart it, and run farhand's setup again.",
                )
            }
        }

        /** With a key that means nothing. Some phones refuse here, and it is better to know first. */
        fun mayTouch() = inject(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_UNKNOWN))

        /** As the power button does. But this one never wakes it, nor does a second one start the camera. */
        fun lock() = pressAlone(KeyEvent.KEYCODE_SLEEP)

        fun isOn(): Boolean =
            (ShellContext.getSystemService(Context.POWER_SERVICE) as PowerManager).isInteractive

        /**
         * A dark screen makes no pictures, and touches don't reach it. Where ADB may not touch it can
         * still look, so a refusal ends nothing.
         */
        fun wake() {
            try {
                if (!isOn()) pressAlone(KeyEvent.KEYCODE_WAKEUP)
            } catch (e: BackendException) {
                HostReport.note("waking the phone", e)
            } catch (e: RuntimeException) {
                HostReport.note("waking the phone", e)
            } catch (e: LinkageError) {
                HostReport.note("waking the phone", e)
            }
        }

        private fun pressAlone(code: Int) {
            val now = SystemClock.uptimeMillis()
            for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                inject(
                    KeyEvent(
                        now, now, action, code, 0, 0,
                        KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD,
                    ),
                )
            }
        }
    }
}
