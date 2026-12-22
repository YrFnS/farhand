package com.yrfns.farhand.files

import android.content.ContentResolver
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.CancellationSignal
import android.os.OperationCanceledException
import android.provider.OpenableColumns
import com.yrfns.farhand.R
import java.io.File
import java.io.IOException
import java.io.InputStream

/**
 * Copies what another app shared into this app's own folder. The core reads files by path, and
 * another app's permission to read lasts only as long as the screen it was given to.
 */
class Outbox(private val context: Context) {
    private val root = File(context.cacheDir, "outgoing")
    private val resolver: ContentResolver = context.contentResolver

    /** At a new start nothing is being sent, so whatever is left is from a run that was cut off. */
    fun clear() {
        root.deleteRecursively()
    }

    class Progress(val name: String, val index: Int, val count: Int, val done: Long, val size: Long?)

    /** Call off the main thread. Throws [IOException] with words for people. */
    fun copy(files: List<Uri>, text: String?, cancel: CancellationSignal, progress: (Progress) -> Unit): List<File> {
        val folder = File(root, System.nanoTime().toString())
        if (!folder.mkdirs()) throw IOException(context.getString(R.string.copy_no_folder))
        try {
            val out = files.mapIndexed { index, uri -> copyOne(uri, folder, index, files.size, cancel, progress) }
            if (text == null) return out
            val note = File(folder, "${context.getString(R.string.shared_text)}.txt").apply { writeText(text) }
            return out + note
        } catch (e: Exception) {
            folder.deleteRecursively()
            throw e
        }
    }

    private fun copyOne(
        uri: Uri,
        folder: File,
        index: Int,
        count: Int,
        cancel: CancellationSignal,
        progress: (Progress) -> Unit,
    ): File {
        // A `file:` link could name this app's own private files, which only we can read.
        if (uri.scheme != ContentResolver.SCHEME_CONTENT) throw IOException(context.getString(R.string.copy_not_shared))
        val (shownName, size) = describe(uri)
        val name = freeName(safeName(shownName ?: uri.lastPathSegment)) { File(folder, it).exists() }
        if (size != null && size > folder.usableSpace) throw IOException(context.getString(R.string.copy_no_space, name))
        val target = File(folder, name)
        try {
            val input = resolver.openInputStream(uri) ?: throw IOException()
            input.use { copy(it, target, cancel) { done -> progress(Progress(name, index, count, done, size)) } }
        } catch (e: IOException) {
            throw IOException(context.getString(R.string.copy_failed, name), e)
        } catch (e: SecurityException) {
            throw IOException(context.getString(R.string.copy_failed, name), e)
        }
        return target
    }

    private fun copy(input: InputStream, target: File, cancel: CancellationSignal, progress: (Long) -> Unit) {
        val buffer = ByteArray(256 * 1024)
        var done = 0L
        var told = 0L
        target.outputStream().use { output ->
            while (true) {
                if (cancel.isCanceled) throw OperationCanceledException()
                val read = input.read(buffer)
                if (read < 0) break
                output.write(buffer, 0, read)
                done += read
                if (done - told >= STEP) {
                    told = done
                    progress(done)
                }
            }
        }
        progress(done)
    }

    private fun describe(uri: Uri): Pair<String?, Long?> = try {
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use(::read)
    } catch (_: RuntimeException) {
        // Some apps answer this badly and still give the file.
        null
    } ?: (null to null)

    private fun read(cursor: Cursor): Pair<String?, Long?>? {
        if (!cursor.moveToFirst()) return null
        val name = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let(cursor::getString)
        val size = cursor.getColumnIndex(OpenableColumns.SIZE).takeIf { it >= 0 && !cursor.isNull(it) }?.let(cursor::getLong)
        return name to size
    }

    private companion object {
        const val STEP = 1024L * 1024
    }
}
