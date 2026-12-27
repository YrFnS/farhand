package com.yrfns.farhand.helper

/** How the last try to start the helper from the phone itself went. */
internal enum class Outcome {
    Never,

    /** For a Wi-Fi. */
    Waiting,
    Started,

    /** The owner hasn't allowed wireless debugging on this Wi-Fi. */
    WifiNotAllowed,

    /** USB debugging, without which nothing of ADB runs for long. */
    DebuggingOff,

    /** Android doesn't know farhand's key any more. */
    KeyRefused,

    /** Android's right to turn wireless debugging on was taken back. */
    NoRight,

    /** The setup's script isn't on the phone any more. */
    NoScript,
    Failed,
    ;

    /**
     * How long to wait before the next of several tries, or null when only
     * another Wi-Fi may change anything. Each try on a Wi-Fi that isn't allowed
     * makes Android ask, so there is one alone.
     */
    fun restMillis(tries: Int): Long? = when (this) {
        Failed -> RESTS.getOrNull(tries - 1)
        Never, Waiting, Started, WifiNotAllowed, DebuggingOff, KeyRefused, NoRight, NoScript -> null
    }

    private companion object {
        val RESTS = listOf(5_000L, 20_000L, 60_000L)
    }
}
