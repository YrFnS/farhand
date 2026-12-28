package com.yrfns.farhand.helper

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import java.io.IOException

/**
 * Lets the setup script on a computer set up [HelperReturn], one step after
 * the other. Each answer is a word: "wait" while the owner is asked, with what
 * Android shows of the key, "ok", or why it didn't work. As with [HelperReceiver] only ADB can call it.
 */
class ReturnReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val returns = HelperReturn.of(context)
        val answer = when (intent.getStringExtra(EXTRA_STEP)) {
            "key" -> {
                val port = intent.getIntExtra(EXTRA_PORT, 0)
                begin { returns.introduce(port) { state = "$WAIT $it" } }
            }
            "return" -> begin {
                val outcome = returns.rehearse()
                if (outcome != Outcome.Started) throw IOException(why(outcome))
            }
            "forget" -> {
                returns.forget()
                "ok"
            }
            "state" -> state
            else -> "farhand doesn't know that step"
        }
        if (isOrderedBroadcast) setResultData(answer)
    }

    private fun begin(work: () -> Unit): String {
        if (state.startsWith(WAIT)) return "something else is still going on"
        state = WAIT
        Thread({
            state = try {
                work()
                "ok"
            } catch (_: SecurityException) {
                why(Outcome.NoRight)
            } catch (e: Exception) {
                // Also what a phone's key store throws, which would end the app here.
                e.message ?: e.javaClass.simpleName
            }
        }, "farhand-return-setup").start()
        return WAIT
    }

    /** For the computer's screen, where farhand speaks English. */
    private fun why(outcome: Outcome): String = when (outcome) {
        Outcome.WifiNotAllowed -> "wireless debugging isn't allowed on this Wi-Fi, or the phone is in none"
        Outcome.DebuggingOff -> "USB debugging is off"
        Outcome.KeyRefused -> "the phone doesn't keep farhand's key: \"Always allow\" wasn't ticked"
        Outcome.NoRight -> "this phone doesn't let farhand turn wireless debugging on"
        Outcome.NoScript -> "the setup script isn't on the phone"
        Outcome.Never, Outcome.Waiting, Outcome.Started, Outcome.Failed -> "wireless debugging couldn't be used"
    }

    private companion object {
        const val EXTRA_STEP = "step"
        const val EXTRA_PORT = "port"
        const val WAIT = "wait"

        @Volatile
        var state = "nothing was begun"
    }
}
