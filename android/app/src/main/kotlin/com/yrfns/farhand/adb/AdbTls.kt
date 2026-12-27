package com.yrfns.farhand.adb

import android.annotation.SuppressLint
import java.net.Socket
import java.security.Principal
import java.security.PrivateKey
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509ExtendedKeyManager
import javax.net.ssl.X509ExtendedTrustManager

/** The encryption of wireless debugging, with a key of our own to show. */
internal object AdbTls {
    private const val VERSION = "TLSv1.3"

    /** Over a connection to this phone on which nothing encrypted was read yet. */
    fun over(socket: Socket, key: AdbKey): Socket {
        val context = SSLContext.getInstance(VERSION)
        context.init(arrayOf(Shown(key)), arrayOf(Anyone), null)
        val host = socket.inetAddress.hostAddress
        val secure = context.socketFactory.createSocket(socket, host, socket.port, true) as SSLSocket
        secure.enabledProtocols = arrayOf(VERSION)
        secure.useClientMode = true
        secure.startHandshake()
        return secure
    }

    /** Shows our key whomever Android says that it knows. */
    private class Shown(private val key: AdbKey) : X509ExtendedKeyManager() {
        override fun chooseClientAlias(types: Array<String>?, issuers: Array<Principal>?, socket: Socket?) = NAME
        override fun chooseEngineClientAlias(types: Array<String>?, issuers: Array<Principal>?, engine: SSLEngine?) = NAME
        override fun getClientAliases(type: String?, issuers: Array<Principal>?): Array<String> = arrayOf(NAME)
        override fun getCertificateChain(name: String?): Array<X509Certificate> = arrayOf(key.certificate)
        override fun getPrivateKey(name: String?): PrivateKey = key.secret
        override fun getServerAliases(type: String?, issuers: Array<Principal>?): Array<String>? = null
        override fun chooseServerAlias(type: String?, issuers: Array<Principal>?, socket: Socket?): String? = null
    }

    /**
     * Android makes a new certificate at each start and nobody can tell whose
     * it is. That does no harm here: the line never leaves this phone, all that
     * goes over it is the name of a script, and the key can't be passed on.
     */
    @SuppressLint("CustomX509TrustManager", "TrustAllX509TrustManager")
    private object Anyone : X509ExtendedTrustManager() {
        override fun checkServerTrusted(chain: Array<X509Certificate>?, type: String?) = Unit
        override fun checkServerTrusted(chain: Array<X509Certificate>?, type: String?, socket: Socket?) = Unit
        override fun checkServerTrusted(chain: Array<X509Certificate>?, type: String?, engine: SSLEngine?) = Unit
        override fun checkClientTrusted(chain: Array<X509Certificate>?, type: String?) = Unit
        override fun checkClientTrusted(chain: Array<X509Certificate>?, type: String?, socket: Socket?) = Unit
        override fun checkClientTrusted(chain: Array<X509Certificate>?, type: String?, engine: SSLEngine?) = Unit
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    private const val NAME = "farhand"
}
