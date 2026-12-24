package com.yrfns.farhand.node

import android.annotation.SuppressLint
import android.content.Context
import android.net.wifi.WifiManager
import android.os.PowerManager

/** Keeps the Wi-Fi and the processor awake for as long as they are needed and no longer. */
class Locks(context: Context) {
    private val wifi = context.getSystemService(WifiManager::class.java)

    /** Android drops the packets that find devices nearby unless someone holds this. */
    private val multicast = wifi?.createMulticastLock("farhand:nearby")?.apply { setReferenceCounted(false) }
    private val lowLatency = wifi?.createWifiLock(LOW_LATENCY, "farhand:session")?.apply { setReferenceCounted(false) }

    /**
     * With the screen off the processor sleeps, whatever services run. The screen may stay off:
     * this is for files, for sound, and for a PC that looks at this phone.
     */
    private val processor = context.getSystemService(PowerManager::class.java)
        ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "farhand:work")?.apply { setReferenceCounted(false) }

    /** [work] is a session, or files on their way. */
    // How long either takes, nobody knows. It ends with the session, which ends with its connection.
    @SuppressLint("WakelockTimeout")
    fun hold(nearby: Boolean, session: Boolean, work: Boolean) {
        processor?.let { if (work) it.acquire() else if (it.isHeld) it.release() }
        multicast?.let { if (nearby) it.acquire() else if (it.isHeld) it.release() }
        lowLatency?.let { if (session) it.acquire() else if (it.isHeld) it.release() }
    }

    private companion object {
        /** `WifiManager.WIFI_MODE_FULL_LOW_LATENCY`: no naps between packets. */
        const val LOW_LATENCY = 4
    }
}
