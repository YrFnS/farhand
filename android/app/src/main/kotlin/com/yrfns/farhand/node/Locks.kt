package com.yrfns.farhand.node

import android.content.Context
import android.net.wifi.WifiManager

/** Keeps the Wi-Fi awake for as long as it is needed and no longer. */
class Locks(context: Context) {
    private val wifi = context.getSystemService(WifiManager::class.java)

    /** Android drops the packets that find devices nearby unless someone holds this. */
    private val multicast = wifi?.createMulticastLock("farhand:nearby")?.apply { setReferenceCounted(false) }
    private val lowLatency = wifi?.createWifiLock(LOW_LATENCY, "farhand:session")?.apply { setReferenceCounted(false) }

    fun hold(nearby: Boolean, session: Boolean) {
        multicast?.let { if (nearby) it.acquire() else if (it.isHeld) it.release() }
        lowLatency?.let { if (session) it.acquire() else if (it.isHeld) it.release() }
    }

    private companion object {
        /** `WifiManager.WIFI_MODE_FULL_LOW_LATENCY`: no naps between packets. */
        const val LOW_LATENCY = 4
    }
}
