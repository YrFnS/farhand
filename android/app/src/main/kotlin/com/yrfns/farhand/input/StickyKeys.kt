package com.yrfns.farhand.input

enum class Modifier(val usage: Int) {
    Ctrl(Usage.CTRL), Shift(Usage.SHIFT), Alt(Usage.ALT), Meta(Usage.META),
}

/**
 * Ctrl, Alt and friends for people with one thumb. A tap keeps one for the next key, a double tap
 * holds it down over there until the next tap.
 */
class StickyKeys(private val send: (usage: Int, down: Boolean) -> Unit) {
    enum class State { Off, Once, Locked }

    private val states = Modifier.entries.associateWith { State.Off }.toMutableMap()
    private var lastTap: Pair<Modifier, Long>? = null

    /** The modifiers of a mouse button that is down now. */
    private var holding = emptyList<Modifier>()
    var onChange: () -> Unit = {}

    fun state(modifier: Modifier) = states.getValue(modifier)
    val active get() = states.values.any { it != State.Off }

    fun tap(modifier: Modifier, now: Long) {
        val again = lastTap?.let { it.first == modifier && now - it.second <= DOUBLE_TAP } == true
        lastTap = modifier to now
        when (state(modifier)) {
            State.Off -> states[modifier] = State.Once
            State.Once -> if (again) {
                states[modifier] = State.Locked
                send(modifier.usage, true)
            } else {
                states[modifier] = State.Off
            }
            State.Locked -> {
                states[modifier] = State.Off
                send(modifier.usage, false)
            }
        }
        onChange()
    }

    /** Presses and lets go of a key, with what waits for it. */
    fun press(usage: Int, vararg with: Modifier) {
        val wrap = waiting() + with.filter { state(it) == State.Off }
        wrap.forEach { send(it.usage, true) }
        send(usage, true)
        send(usage, false)
        wrap.reversed().forEach { send(it.usage, false) }
        used()
    }

    /** Call around a mouse button, so that Ctrl and a click go together. */
    fun buttonDown() {
        holding = waiting()
        holding.forEach { send(it.usage, true) }
    }

    fun buttonUp() {
        if (holding.isEmpty()) return
        holding.reversed().forEach { send(it.usage, false) }
        holding = emptyList()
        used()
    }

    /** The other device has let go of everything by itself. */
    fun forget() {
        states.keys.forEach { states[it] = State.Off }
        holding = emptyList()
        lastTap = null
        onChange()
    }

    private fun waiting() = states.filterValues { it == State.Once }.keys.toList()

    private fun used() {
        val waiting = waiting()
        if (waiting.isEmpty()) return
        waiting.forEach { states[it] = State.Off }
        onChange()
    }

    private companion object {
        const val DOUBLE_TAP = 400L
    }
}
