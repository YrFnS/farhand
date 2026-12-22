package com.yrfns.farhand.node

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler

/**
 * Says when the phone uses another network, as when it leaves the Wi-Fi. Android tells only the
 * app, not the core, and a session would end over it.
 */
class NetworkWatch(context: Context, private val main: Handler, private val changed: () -> Unit) {
    private val networks = context.getSystemService(ConnectivityManager::class.java)
    private var back: ConnectivityManager.NetworkCallback? = null

    /** Android calls it from a thread of its own. */
    private inner class Back : ConnectivityManager.NetworkCallback() {
        /** Android leaves a Wi-Fi that lost the internet for the mobile network, and keeps both. */
        private val working = mutableSetOf<Network>()

        override fun onAvailable(network: Network) = tell()
        /** The same network with other addresses. */
        override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) = tell()
        override fun onLost(network: Network) {
            working -= network
            tell()
        }

        /** Comes often, mostly about the signal. */
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
            val works = capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
            if (if (works) working.add(network) else working.remove(network)) tell()
        }

        private fun tell() {
            main.post { if (back === this) changed() }
        }
    }

    /** Only while a node runs, so that nothing is told to nobody. */
    fun watch(want: Boolean) {
        val old = back
        if (want == (old != null)) return
        back = if (want) Back().also { networks.registerNetworkCallback(any(), it) } else null
        old?.let(networks::unregisterNetworkCallback)
    }

    /** A VPN is one too, and a Wi-Fi without internet may lead to the owner's PC. */
    private fun any(): NetworkRequest = NetworkRequest.Builder()
        .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        .build()
}
