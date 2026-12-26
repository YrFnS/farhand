package com.yrfns.farhand.host

import android.content.ClipData
import android.content.ClipDescription
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import com.yrfns.farhand.core.ClipboardContent
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream

/** Between Android's clipboard and farhand's. */
internal object Clips {
    /** The core has a limit of its own, which can be smaller. */
    private const val MOST_BYTES = 32 * 1024 * 1024
    private const val MOST_PIXELS = 64_000_000L
    /** Android passes a clip in one piece, which can't be large. */
    private const val MOST_FILES = 500

    fun isSecret(description: ClipDescription?): Boolean =
        description?.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) ?: false

    /** Null when there is nothing farhand can carry, or an app marked it as secret. */
    fun read(context: Context, clip: ClipData): ClipboardContent? {
        if (clip.itemCount == 0 || isSecret(clip.description)) return null
        val item = clip.getItemAt(0)
        val png = if (clip.description.hasMimeType("image/*")) picture(context, item) else null
        val content = ClipboardContent(item.text?.toString(), item.htmlText, png)
        return content.takeIf { it.text != null || it.html != null || it.png != null }
    }

    private fun picture(context: Context, item: ClipData.Item): ByteArray? {
        val uri = item.uri ?: return null
        return try {
            context.contentResolver.openInputStream(uri)?.use { readUpTo(it, MOST_BYTES) }?.let(::asPng)
        } catch (_: IOException) {
            null
        } catch (_: SecurityException) {
            // The app that copied it is gone, and its permission with it.
            null
        }
    }

    /** Null when there is more, because half a picture is none. */
    fun readUpTo(input: InputStream, most: Int): ByteArray? {
        val all = ByteArrayOutputStream()
        val part = ByteArray(64 * 1024)
        while (true) {
            val got = input.read(part)
            if (got < 0) return all.toByteArray()
            if (all.size() + got > most) return null
            all.write(part, 0, got)
        }
    }

    private fun asPng(bytes: ByteArray): ByteArray? {
        if (isPng(bytes)) return bytes
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outWidth.toLong() * bounds.outHeight > MOST_PIXELS) return null
        val picture = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return null
        val png = ByteArrayOutputStream()
        picture.compress(Bitmap.CompressFormat.PNG, 100, png)
        picture.recycle()
        return png.toByteArray()
    }

    fun isPng(bytes: ByteArray): Boolean =
        bytes.size > PNG.size && PNG.indices.all { bytes[it] == PNG[it] }

    private val PNG = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)

    fun write(context: Context, content: ClipboardContent): ClipData? {
        val text = content.text
        val html = content.html
        val png = content.png
        return when {
            png != null -> {
                val uri = ClipProvider.keep(context, png)
                val clip = ClipData(ClipDescription(LABEL, arrayOf("image/png")), ClipData.Item(uri))
                if (text != null) clip.addItem(ClipData.Item(text))
                clip
            }
            html != null -> ClipData.newHtmlText(LABEL, text ?: html, html)
            text != null -> ClipData.newPlainText(LABEL, text)
            else -> null
        }
    }

    /** Folders have no address on Android, so the files in them go one by one. */
    fun write(context: Context, paths: List<String>): ClipData? {
        val files = paths.flatMap { path -> File(path).walk().filter { it.isFile } }.take(MOST_FILES)
        if (files.isEmpty()) return null
        val types = files.map { ClipProvider.type(it.name) }.distinct().toTypedArray()
        val items = ClipProvider.lend(context, files).map { ClipData.Item(it) }
        val clip = ClipData(ClipDescription(LABEL, types), items.first())
        items.drop(1).forEach(clip::addItem)
        return clip
    }

    /** Files that came from another device don't go back there. */
    fun isOurs(context: Context, clip: ClipData) =
        clip.itemCount > 0 && clip.getItemAt(0).uri?.authority == ClipProvider.authority(context)

    private const val LABEL = "farhand"
}
