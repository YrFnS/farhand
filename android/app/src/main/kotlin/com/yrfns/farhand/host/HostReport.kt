package com.yrfns.farhand.host

import android.Manifest
import android.accessibilityservice.AccessibilityServiceInfo
import android.app.ActivityManager
import android.app.AppOpsManager
import android.app.KeyguardManager
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaCodecList
import android.os.Build
import android.os.PowerManager
import android.os.Process
import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.helper.HelperLink
import com.yrfns.farhand.helper.HelperReturn
import java.io.File
import java.io.IOException
import java.time.Instant

/**
 * What went wrong on this phone lately, and a text about it that its owner can send to whoever
 * mends farhand: nobody has a debugger at hand. It holds no names, addresses, keys or typed text.
 */
object HostReport {
    /** Kept from before the process ended, so that a crash can still be told of. */
    private const val CRASH = "last-crash.txt"
    private const val FRAMES = 25
    private val problems = Problems()
    private var watching = false

    /** The helper has no app around it and writes to its log instead. */
    @Volatile
    internal var echo: ((String) -> Unit)? = null

    /** The last problem in a sentence, for the app's screen. */
    val last: String? get() = problems.last

    internal fun note(where: String, e: Throwable) =
        note(where, (e as? BackendException)?.message ?: describe(e))

    internal fun note(where: String, what: String) {
        val new = problems.add(System.currentTimeMillis(), where, what)
        echo?.invoke("$where: $what")
        if (new) HostChanges.tell()
    }

    /** Never with an error's own message, because it can hold what was typed or copied. */
    internal fun describe(e: Throwable): String = generateSequence(e) { it.cause }.take(4).joinToString(" from ") {
        val at = it.stackTrace.firstOrNull()
        it.javaClass.simpleName + if (at == null) "" else " in ${at.className.substringAfterLast('.')}.${at.methodName}"
    }

    /** Writes down what ends the app, and then lets it end as it would have. */
    internal fun watchCrashes(context: Context) {
        if (watching) return
        watching = true
        val file = File(context.noBackupFilesDir, CRASH)
        val before = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            try {
                file.writeText("${Instant.now()} on ${thread.name}\n${trace(e)}")
            } catch (_: IOException) {
                // A full disk is no reason to keep Android from hearing of it.
            }
            before?.uncaughtException(thread, e)
        }
    }

    internal fun trace(e: Throwable): String = generateSequence(e) { it.cause }.take(4).joinToString("\ncaused by ") {
        it.javaClass.name + it.stackTrace.take(FRAMES).joinToString("") { frame -> "\n    at $frame" }
    }

    /** Takes a moment. Every part stands alone, so that one that fails doesn't hide the others. */
    internal fun text(context: Context, status: HostStatus): String = buildString {
        part("farhand") { version(context) }
        part("Phone") { "${Build.MANUFACTURER} ${Build.MODEL}, ${Build.DISPLAY}" }
        part("Android") { "${Build.VERSION.RELEASE} (${Build.VERSION.SDK_INT}), patch ${Build.VERSION.SECURITY_PATCH}" }
        part("Screen") { screen(context) }
        part("Showing the screen") { "${status.screen}, ${if (status.asksFirst) "asks first" else "without asking"}" }
        part("Touch") { status.touch.name }
        part("Sound") { status.sound.name }
        part("Clipboard") { status.clipboard.name }
        part("Switches") { switches(context, status) }
        part("Helper") { HelperLink.of(context).story }
        part("Helper after a restart") { HelperReturn.of(context).run { if (on) "by itself, last: $outcome" else "from a computer" } }
        part("Encoders") { encoders() }
        part("Problems") { problems.lines().ifEmpty { listOf("none since the app started") }.joinToString("\n  ", "\n  ") }
        part("Earlier ends") { ends(context) }
        part("Last crash") { crash(context) }
    }

    private fun StringBuilder.part(name: String, value: () -> String) {
        val text = try {
            value()
        } catch (e: Exception) {
            "can't tell (${describe(e)})"
        }
        append(name).append(": ").append(text).append('\n')
    }

    private fun version(context: Context): String =
        context.packageManager.getPackageInfo(context.packageName, 0).run { "$versionName ($longVersionCode)" }

    private fun screen(context: Context): String {
        val now = PhoneScreen(context).geometry()
        val locked = context.getSystemService(KeyguardManager::class.java).isKeyguardLocked
        val on = if (Wake.isOn(context)) "on" else "off"
        return "${now.size.width}x${now.size.height} at ${now.dpi} dpi, $on, ${if (locked) "locked" else "unlocked"}"
    }

    private fun switches(context: Context, status: HostStatus): String {
        val ops = context.getSystemService(AppOpsManager::class.java)
        val service = TouchService.running
        fun yes(name: String, on: Boolean) = "$name ${if (on) "yes" else "no"}"
        fun op(name: String) =
            ops.unsafeCheckOpNoThrow(name, Process.myUid(), context.packageName) == AppOpsManager.MODE_ALLOWED
        return listOf(
            yes("notifications", status.canShowNotice),
            yes("recording", PhoneSound.allowed(context)),
            yes("local network", context.checkSelfPermission(HostSetup.ACCESS_LOCAL_NETWORK) == GRANTED),
            yes("share without asking", HostSetup.captureAllowed(context)),
            yes("turn the screen on", op("android:turn_screen_on")),
            yes("accessibility", service != null),
            yes(
                "typing", service != null &&
                    service.serviceInfo.flags and AccessibilityServiceInfo.FLAG_INPUT_METHOD_EDITOR != 0,
            ),
            yes("no battery limits", context.getSystemService(PowerManager::class.java)
                .isIgnoringBatteryOptimizations(context.packageName)),
            yes("boot", context.checkSelfPermission(Manifest.permission.RECEIVE_BOOT_COMPLETED) == GRANTED &&
                HostStart.atBoot(context)),
        ).joinToString()
    }

    private fun encoders(): String = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
        .filter { info -> info.isEncoder && info.supportedTypes.any { it.equals(AVC, true) || it.equals(HEVC, true) } }
        .joinToString { "${it.name}${if (it.isHardwareAccelerated) "" else " (software)"}" }

    private fun ends(context: Context): String = context.getSystemService(ActivityManager::class.java)
        .getHistoricalProcessExitReasons(null, 0, 5)
        .joinToString("\n  ", "\n  ") { "${Instant.ofEpochMilli(it.timestamp)} reason ${it.reason} ${it.description.orEmpty()}" }

    private fun crash(context: Context): String {
        val file = File(context.noBackupFilesDir, CRASH)
        return if (file.exists()) file.readText() else "none"
    }

    private const val AVC = "video/avc"
    private const val HEVC = "video/hevc"
    private const val GRANTED = PackageManager.PERMISSION_GRANTED
}

/** The last few problems. One that comes again and again takes one place, and is counted. */
internal class Problems {
    private class Problem(val where: String, val what: String, var at: Long, var times: Int = 1)

    private val all = ArrayDeque<Problem>()

    @get:Synchronized
    val last: String? get() = all.lastOrNull()?.what

    /** False when it was the last one already. */
    @Synchronized
    fun add(at: Long, where: String, what: String): Boolean {
        val same = all.lastOrNull()
        if (same != null && same.where == where && same.what == what) {
            same.at = at
            same.times++
            return false
        }
        if (all.size == MOST) all.removeFirst()
        all.addLast(Problem(where, what.take(MOST_LETTERS), at))
        return true
    }

    @Synchronized
    fun lines(): List<String> = all.map {
        "${Instant.ofEpochMilli(it.at)} ${it.where}: ${it.what}" + if (it.times > 1) " (${it.times} times)" else ""
    }

    private companion object {
        const val MOST = 20
        const val MOST_LETTERS = 400
    }
}
