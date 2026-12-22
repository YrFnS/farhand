package com.yrfns.farhand.lock

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.os.SystemClock
import com.yrfns.farhand.settings.AppPrefs

/**
 * Asks for the owner before the app shows anything. This phone can control other devices, so a
 * phone that was put down unlocked must not be enough.
 */
class AppLock(private val context: Context, private val prefs: AppPrefs) {
    private val policy = LockPolicy()
    private val now get() = SystemClock.elapsedRealtime()

    /** Without a screen lock there is nothing to ask for. The home screen says so. */
    val possible get() = context.getSystemService(KeyguardManager::class.java).isDeviceSecure

    /** Whether the app's screens may show without asking. */
    fun open(): Boolean =
        !prefs.lockOpening || !possible || policy.open(now, prefs.lockAfterSeconds * 1_000L)

    fun left() = policy.left(now)

    /** Asks before connecting, unless the owner answered a moment ago. */
    fun beforeConnecting(activity: Activity, title: CharSequence, then: () -> Unit) {
        if (!prefs.lockConnecting || !possible || policy.fresh(now)) return then()
        ask(activity, title) { if (it) then() }
    }

    /**
     * Shows Android's own question: a finger, a face, or the phone's PIN. Returns what takes it
     * away again.
     */
    fun ask(activity: Activity, title: CharSequence, answer: (Boolean) -> Unit): CancellationSignal {
        val cancel = CancellationSignal()
        BiometricPrompt.Builder(activity)
            .setTitle(title)
            .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL)
            .build()
            .authenticate(cancel, activity.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    policy.unlocked(now)
                    answer(true)
                }

                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) = answer(false)
            })
        return cancel
    }
}
