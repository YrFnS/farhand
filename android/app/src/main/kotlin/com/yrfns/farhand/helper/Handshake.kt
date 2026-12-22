package com.yrfns.farhand.helper

import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.net.Socket
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * Both ends show that they know the token without saying it. Another app that
 * takes the helper's port after it died learns nothing, and can't pass for it.
 */
internal object Handshake {
    const val TOKEN_BYTES = 32
    private const val NONCE_BYTES = 16
    private const val PROOF_BYTES = 32

    /** How long a stranger may hold a connection. */
    private const val PATIENCE_MILLIS = 3_000

    /** Raised with every change to a message, so that an old helper is never half understood. */
    private const val VERSION = "farhand helper 1"

    fun newToken(): ByteArray = ByteArray(TOKEN_BYTES).also(SecureRandom()::nextBytes)

    /** The app's side. */
    fun ask(socket: Socket, token: ByteArray, channel: Channel) = patiently(socket) { input, output ->
        val theirs = ByteArray(NONCE_BYTES).also(input::readFully)
        val ours = ByteArray(NONCE_BYTES).also(SecureRandom()::nextBytes)
        output.writeByte(channel.ordinal)
        output.write(ours)
        output.write(proof(token, "app", channel, theirs, ours))
        output.flush()
        val answer = ByteArray(PROOF_BYTES).also(input::readFully)
        if (!MessageDigest.isEqual(answer, proof(token, "helper", channel, theirs, ours))) {
            throw IOException("something else answers on the helper's port")
        }
    }

    /** The helper's side. Says nothing to a stranger, and throws. */
    fun answer(socket: Socket, token: ByteArray): Channel = patiently(socket) { input, output ->
        val ours = ByteArray(NONCE_BYTES).also(SecureRandom()::nextBytes)
        output.write(ours)
        output.flush()
        val channel = Channel.entries.getOrNull(input.readUnsignedByte())
            ?: throw IOException("an unknown channel")
        val theirs = ByteArray(NONCE_BYTES).also(input::readFully)
        val said = ByteArray(PROOF_BYTES).also(input::readFully)
        if (!MessageDigest.isEqual(said, proof(token, "app", channel, ours, theirs))) {
            throw IOException("wrong token")
        }
        output.write(proof(token, "helper", channel, ours, theirs))
        output.flush()
        channel
    }

    private fun proof(
        token: ByteArray,
        side: String,
        channel: Channel,
        helperNonce: ByteArray,
        appNonce: ByteArray,
    ): ByteArray = Mac.getInstance("HmacSHA256").run {
        init(SecretKeySpec(token, algorithm))
        // Every part has a fixed length, so none can pass for another.
        update("$VERSION ${side.padEnd(6)} ${channel.ordinal}".toByteArray())
        update(helperNonce)
        update(appNonce)
        doFinal()
    }

    /**
     * Reads without a buffer, because what follows belongs to [Wire]. The
     * whole handshake has a limit, not each byte of it.
     */
    private fun <T> patiently(socket: Socket, talk: (DataInputStream, DataOutputStream) -> T): T {
        val until = System.nanoTime() + PATIENCE_MILLIS * 1_000_000L
        val raw = socket.getInputStream()
        val input = DataInputStream(object : java.io.InputStream() {
            override fun read(): Int {
                check()
                return raw.read()
            }

            override fun read(to: ByteArray, offset: Int, length: Int): Int {
                check()
                return raw.read(to, offset, length)
            }

            private fun check() {
                val rest = (until - System.nanoTime()) / 1_000_000
                if (rest <= 0) throw IOException("too slow")
                socket.soTimeout = rest.toInt().coerceAtLeast(1)
            }
        })
        socket.soTimeout = PATIENCE_MILLIS
        val result = talk(input, DataOutputStream(socket.getOutputStream()))
        socket.soTimeout = 0
        return result
    }
}

internal fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }

/** For text that was checked to be hexadecimal. */
internal fun String.fromHex(): ByteArray = chunked(2).map { it.toInt(16).toByte() }.toByteArray()
