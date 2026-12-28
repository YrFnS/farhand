package com.yrfns.farhand.adb

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.Signature
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.interfaces.RSAPrivateCrtKey
import java.security.interfaces.RSAPublicKey
import java.security.spec.PKCS8EncodedKeySpec
import java.security.spec.RSAPublicKeySpec
import java.util.Base64

/** A key for this phone's own debugging, as each computer that uses ADB has one. */
internal class AdbKey(val secret: PrivateKey, private val public: RSAPublicKey) {
    /** To be kept where nobody else reads it. */
    val bytes: ByteArray get() = secret.encoded

    /** The key's public half as Android keeps it in its list, and shows it in its settings. */
    val line: String get() = Base64.getEncoder().encodeToString(listed()) + " farhand@this-phone"

    /** What Android shows of the key when it asks the owner about it. */
    val fingerprint: String
        get() = MessageDigest.getInstance("MD5").digest(listed()).joinToString(":") { "%02X".format(it) }

    /** Android looks only at the key in it, so it is valid for all time and says little else. */
    val certificate: X509Certificate by lazy {
        val name = der(SEQUENCE, der(SET, der(SEQUENCE, COMMON_NAME, der(UTF8_TEXT, "farhand".toByteArray()))))
        val body = der(
            SEQUENCE,
            // The third version, which is written as 2.
            der(FIRST_FIELD, der(INTEGER, byteArrayOf(2))),
            der(INTEGER, byteArrayOf(1)),
            SHA256_WITH_RSA,
            name,
            der(SEQUENCE, der(SHORT_TIME, "200101000000Z".toByteArray()), der(LONG_TIME, "99991231235959Z".toByteArray())),
            name,
            public.encoded,
        )
        val signature = Signature.getInstance("SHA256withRSA").run {
            initSign(secret)
            update(body)
            sign()
        }
        // The zero says that no bits are left over.
        val whole = der(SEQUENCE, body, SHA256_WITH_RSA, der(BITS, byteArrayOf(0) + signature))
        CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(whole)) as X509Certificate
    }

    /**
     * Android's own form of an RSA key: its length in words, two numbers that
     * only make the arithmetic quicker, and the key. All of it smallest first.
     */
    private fun listed(): ByteArray {
        val word = BigInteger.ONE.shiftLeft(32)
        val inverse = word - public.modulus.modInverse(word)
        val square = BigInteger.valueOf(2).modPow(BigInteger.valueOf(2L * BITS_LONG), public.modulus)
        return ByteBuffer.allocate(3 * Int.SIZE_BYTES + 2 * BYTES_LONG).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(BYTES_LONG / Int.SIZE_BYTES)
            .putInt(inverse.toInt())
            .put(smallestFirst(public.modulus))
            .put(smallestFirst(square))
            .putInt(public.publicExponent.toInt())
            .array()
    }

    private fun smallestFirst(number: BigInteger): ByteArray {
        val bytes = number.toByteArray().reversedArray()
        // Java puts a zero before a number that would look negative.
        return bytes.copyOf(BYTES_LONG)
    }

    companion object {
        /** Android takes no other length. */
        private const val BITS_LONG = 2048
        private const val BYTES_LONG = BITS_LONG / 8

        private const val INTEGER = 0x02
        private const val BITS = 0x03
        private const val UTF8_TEXT = 0x0c
        private const val SHORT_TIME = 0x17
        private const val LONG_TIME = 0x18
        private const val SEQUENCE = 0x30
        private const val SET = 0x31
        private const val FIRST_FIELD = 0xa0

        /** 2.5.4.3 */
        private val COMMON_NAME = byteArrayOf(0x06, 0x03, 0x55, 0x04, 0x03)

        /** 1.2.840.113549.1.1.11, and no parameters. */
        private val SHA256_WITH_RSA = der(
            SEQUENCE,
            byteArrayOf(0x06, 0x09, 0x2a, 0x86.toByte(), 0x48, 0x86.toByte(), 0xf7.toByte(), 0x0d, 0x01, 0x01, 0x0b),
            byteArrayOf(0x05, 0x00),
        )

        fun make(): AdbKey = KeyPairGenerator.getInstance("RSA").run {
            initialize(BITS_LONG)
            generateKeyPair().let { AdbKey(it.private, it.public as RSAPublicKey) }
        }

        fun read(bytes: ByteArray): AdbKey {
            val keys = KeyFactory.getInstance("RSA")
            val secret = keys.generatePrivate(PKCS8EncodedKeySpec(bytes)) as RSAPrivateCrtKey
            val public = keys.generatePublic(RSAPublicKeySpec(secret.modulus, secret.publicExponent))
            return AdbKey(secret, public as RSAPublicKey)
        }

        /** One element as certificates are written: what it is, how long, and what is in it. */
        private fun der(kind: Int, vararg parts: ByteArray): ByteArray {
            val length = parts.sumOf { it.size }
            return ByteArrayOutputStream().apply {
                write(kind)
                when {
                    length < 0x80 -> write(length)
                    length < 0x100 -> write(byteArrayOf(0x81.toByte(), length.toByte()))
                    else -> write(byteArrayOf(0x82.toByte(), (length shr 8).toByte(), length.toByte()))
                }
                parts.forEach(::write)
            }.toByteArray()
        }
    }
}
