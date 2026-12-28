package com.yrfns.farhand.checks.adb

import com.yrfns.farhand.adb.AdbKey
import com.yrfns.farhand.adb.AdbLine
import com.yrfns.farhand.adb.KeyNotTrusted
import com.yrfns.farhand.checks.host.check
import com.yrfns.farhand.checks.host.here
import com.yrfns.farhand.checks.host.refuses
import com.yrfns.farhand.checks.host.same
import java.io.DataInputStream
import java.io.EOFException
import java.io.IOException
import java.math.BigInteger
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.KeyFactory
import java.security.KeyStore
import java.security.cert.X509Certificate
import java.security.interfaces.RSAPublicKey
import java.security.spec.RSAPublicKeySpec
import java.util.Base64
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

// The app's side of ADB against a made-up phone, which keeps to what the source of Android's own does.

private val ours = AdbKey.make()

fun main() {
    keys()
    encrypted()
    introduced()
}

private const val CONNECT = 0x4e584e43
private const val AUTH = 0x48545541
private const val ENCRYPT = 0x534c5453
private const val OPEN = 0x4e45504f
private const val OKAY = 0x59414b4f
private const val WRITE = 0x45545257
private const val CLOSE = 0x45534c43

private class Packet(val command: Int, val first: Int, val second: Int, val body: ByteArray)

/** One end of a line, on Android's side. */
private class End(var socket: Socket) {
    fun send(command: Int, first: Int, second: Int, body: ByteArray = ByteArray(0)) {
        val sum = body.sumOf { it.toInt() and 0xff }
        val packet = ByteBuffer.allocate(24 + body.size).order(ByteOrder.LITTLE_ENDIAN)
        intArrayOf(command, first, second, body.size, sum, command.inv()).forEach(packet::putInt)
        socket.getOutputStream().write(packet.put(body).array())
    }

    fun receive(): Packet {
        val input = DataInputStream(socket.getInputStream())
        val header = ByteBuffer.wrap(ByteArray(24).also(input::readFully)).order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
        val body = ByteArray(header[3]).also(input::readFully)
        same(header[5], header[0].inv())
        same(header[4], body.sumOf { it.toInt() and 0xff })
        return Packet(header[0], header[1], header[2], body)
    }

    /** Takes whichever certificate and says whose key was in it, as Android does. */
    fun encrypt(): RSAPublicKey {
        var shown: RSAPublicKey? = null
        val phone = AdbKey.make()
        val store = KeyStore.getInstance("PKCS12").apply {
            load(null)
            setKeyEntry("phone", phone.secret, CharArray(0), arrayOf(phone.certificate))
        }
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(store, CharArray(0)) }
        val takes = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, type: String) {
                shown = chain.single().publicKey as RSAPublicKey
            }
            override fun checkServerTrusted(chain: Array<X509Certificate>, type: String) = Unit
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val context = SSLContext.getInstance("TLSv1.3").apply { init(keys.keyManagers, arrayOf(takes), null) }
        val secure = context.socketFactory.createSocket(socket, "", socket.port, true) as SSLSocket
        secure.useClientMode = false
        secure.needClientAuth = true
        secure.enabledProtocols = arrayOf("TLSv1.3")
        secure.startHandshake()
        socket = secure
        return shown!!
    }
}

/** A phone that takes one connection. What went wrong on its side is in [problems]. */
private class Phone(talk: (End) -> Unit) : AutoCloseable {
    private val server = ServerSocket(0, 1, here)
    val port = server.localPort
    val problems = LinkedBlockingQueue<Throwable>()
    private val thread = Thread {
        try {
            server.accept().use { talk(End(it.apply { soTimeout = 5_000 })) }
        } catch (_: java.net.SocketException) {
            // The other side has gone, as it may.
        } catch (e: Throwable) {
            problems += e
        }
    }.apply { isDaemon = true; start() }

    override fun close() {
        thread.join(5_000)
        server.close()
        problems.poll()?.let { throw AssertionError("the phone's side: $it", it) }
    }
}

/** Android's list of keys, read the way `android_pubkey_decode` reads it. */
private fun listed(line: String): RSAPublicKey {
    val key = ByteBuffer.wrap(Base64.getDecoder().decode(line.substringBefore(' '))).order(ByteOrder.LITTLE_ENDIAN)
    same(key.remaining(), 524)
    same(key.getInt(), 64)
    key.getInt()
    val modulus = BigInteger(1, ByteArray(256).also(key::get).reversedArray())
    key.position(key.position() + 256)
    val spec = RSAPublicKeySpec(modulus, BigInteger.valueOf(key.getInt().toLong()))
    return KeyFactory.getInstance("RSA").generatePublic(spec) as RSAPublicKey
}

private fun keys() {
    check("a key is written as Android's own adb writes it") {
        // `adb keygen` made this one, and only its public half was kept.
        val theirs = AdbChecks.LINE.substringBefore(' ')
        val again = AdbKey(ours.secret, listed(theirs)).line.substringBefore(' ')
        same(again, theirs)
    }
    check("a key survives being kept") {
        val again = AdbKey.read(ours.bytes)
        same(again.line, ours.line)
        same(again.certificate.publicKey, ours.certificate.publicKey)
    }
    check("its fingerprint is the one that Android shows") {
        // As AdbDebuggingManager does it, for a key that `adb keygen` made.
        val key = AdbKey(ours.secret, listed(AdbChecks.LINE.substringBefore(' ')))
        same(key.fingerprint, AdbChecks.FINGERPRINT)
    }
    check("the certificate holds the key, is signed with it and never ends") {
        val certificate = ours.certificate
        certificate.verify(certificate.publicKey)
        certificate.checkValidity(java.util.Date(4_000_000_000_000))
        same(certificate.publicKey, listed(ours.line))
        same(certificate.subjectX500Principal.name, "CN=farhand")
    }
}

/** As wireless debugging does it, up to a key that it knows. */
private fun End.letIn(known: RSAPublicKey = listed(ours.line)): Boolean {
    same(receive().run { command to String(body) }, CONNECT to "host::\u0000")
    send(ENCRYPT, 0x01000000, 0)
    same(receive().run { command to first }, ENCRYPT to 0x01000000)
    if (encrypt() != known) return false
    send(CONNECT, 0x01000001, 1 shl 20, "device::ro.product.name=made-up;features=shell_v2,cmd".toByteArray())
    return true
}

private fun encrypted() {
    check("a command runs, and what it says comes back whole") {
        val long = "x".repeat(5_000)
        Phone { end ->
            check(end.letIn())
            val asked = end.receive()
            same(asked.run { Triple(command, second, String(body)) }, Triple(OPEN, 0, "exec:sh a.sh helper\u0000"))
            end.send(OKAY, 77, asked.first)
            for (part in listOf("The helper ", "runs. ", long)) {
                end.send(WRITE, 77, asked.first, part.toByteArray())
                same(end.receive().run { Triple(command, first, second) }, Triple(OKAY, asked.first, 77))
            }
            end.send(CLOSE, 0, asked.first)
        }.use { phone ->
            AdbLine.open(phone.port, ours).use { same(it.run("sh a.sh helper"), "The helper runs. $long") }
        }
    }
    check("a key that the phone doesn't know is told from everything else") {
        Phone { it.letIn(known = listed(AdbChecks.LINE)) }.use { phone ->
            refuses<KeyNotTrusted> { AdbLine.open(phone.port, ours) }
        }
    }
    check("a phone that says no more isn't taken for one that refuses the key") {
        Phone { end ->
            end.receive()
            end.send(ENCRYPT, 0x01000000, 0)
            end.receive()
            end.encrypt()
            Thread.sleep(3_500)
        }.use { phone -> refuses<SocketTimeoutException> { AdbLine.open(phone.port, ours) } }
    }
    check("something else on that port is left alone") {
        val talks = listOf<(End) -> Unit>(
            { it.socket.getOutputStream().write("HTTP/1.1 400 Bad Request\r\n\r\n".toByteArray()) },
            { it.send(AUTH, 1, 0, ByteArray(20)) },
            { end -> end.receive(); end.send(ENCRYPT, 0, 0, ByteArray(300 * 1024)) },
        )
        for (talk in talks) {
            Phone(talk).use { phone ->
                val why = runCatching { AdbLine.open(phone.port, ours) }.exceptionOrNull()
                check(why is IOException && why !is KeyNotTrusted) { "$why" }
            }
        }
        refuses<IOException> { AdbLine.open(ServerSocket(0, 1, here).use { it.localPort }, ours) }
    }
    check("one that talks without end is left") {
        Phone { end ->
            end.letIn()
            val asked = end.receive().first
            while (true) {
                end.send(OKAY, 7, asked)
                Thread.sleep(50)
            }
        }.use { phone ->
            val begun = System.nanoTime()
            AdbLine.open(phone.port, ours, 1_000).use { line -> refuses<IOException> { line.run("true") } }
            check(System.nanoTime() - begun < 3_000_000_000) { "it went on for too long" }
        }
    }
    check("a line that breaks during a command is an error") {
        Phone { end ->
            end.letIn()
            end.send(OKAY, 7, end.receive().first)
        }.use { phone -> AdbLine.open(phone.port, ours).use { line -> refuses<IOException> { line.run("true") } } }
    }
}

private fun introduced() {
    check("the owner's yes is waited for, and nothing is signed") {
        val said = LinkedBlockingQueue<Packet>()
        Phone { end ->
            end.receive()
            end.send(AUTH, 1, 0, ByteArray(20) { it.toByte() })
            said += end.receive()
            Thread.sleep(300)
            end.send(CONNECT, 0x01000001, 4096, "device::".toByteArray())
        }.use { AdbLine.introduce(it.port, ours, 5_000) }
        val key = said.poll(1, TimeUnit.SECONDS)!!
        same(key.command to key.first, AUTH to 3)
        same(String(key.body), ours.line + "\u0000")
    }
    check("no answer is a no") {
        Phone { end ->
            end.receive()
            end.send(AUTH, 1, 0, ByteArray(20))
            end.receive()
            try {
                end.receive()
            } catch (_: EOFException) {
                // It has given up.
            }
        }.use { phone -> refuses<KeyNotTrusted> { AdbLine.introduce(phone.port, ours, 300) } }
    }
}

private object AdbChecks {
    const val FINGERPRINT = "51:30:F9:27:D5:2F:EA:66:65:AB:14:8C:E3:C3:77:D1"
    const val LINE =
        "QAAAACHMPg8fSHzeSmxNC26889rKodehFq2FrMEpw+K6VOBxWqmCTVLXcwnmWcWRUSE+30fSuoH1N/1emBUCqflapYx6Wgpag8ZY" +
            "3/Th/+81OakwAL1ud9wOwyqC/XFpAgw2+v3dlFN6TaeyxcKIj+et3z3+k/BzP/pc/0ZSSFVdtgjqMYST6s/D3r0SI86piGoSWl0I" +
            "qo9xgBkWQt3aqfrxUcsVTI7rF5gbOVKG4qiYaLgQhOFMSgOy8X6kvs41pc/zqbBqIGB5fqYlKEbwT21ttAFPTcQBPecI9ds0nCSA" +
            "BLpYbmrOvQ5DoyEojTodlK0KUEbsmCVus7b/+DjJMsL4iWEYyye2pAZfnXTevgxbCx2OUTlXoDi8D5dVaz7lKgnkurr3TOtGhPus" +
            "XVodRxOHC5dlMOqkne32z1SFCrQkbFlMoBhchX6y21Q4fy6Hc6nYwFxGcPUyCXVSKUrTg7+mB2yrZRB7PHEEKswLdVvoBChVsV8n" +
            "xsR/56BnmWcYQPhM6YMIOjrOK1lpNp1X8sH8Je0+luyspujECN6YSWFhMz9QvRrdkqUA+65Nakj0mbisSPeQOm76mmXtXcLcoUVD" +
            "4J43Uk9++JtOLirQdUcmlFLYjZ4PEDsWzH7DQVvB1ldRncq4rXOr+qHroOyI/v8n/gXUQ/BLTL3/gCg/FAw43SxYkquDjAEAAQA=" +
            " someone"
}
