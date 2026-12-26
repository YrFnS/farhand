package com.yrfns.farhand.host

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * Lends out the picture or the files that farhand put on the clipboard last. Android lets whoever
 * pastes them read them, and nobody else.
 */
class ClipProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun getType(uri: Uri): String = type(file(uri).name)

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw FileNotFoundException("this can only be read")
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor {
        val file = file(uri)
        return MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply {
            addRow(arrayOf<Any>(if (uri.pathSegments.size > 1) file.name else "clipboard.png", file.length()))
        }
    }

    /** Only what [keep] or [lend] gave out last: a path from outside never reaches the disk. */
    private fun file(uri: Uri): File {
        if (uri.pathSegments.size > 1) {
            return lent[uri.pathSegments.first()] ?: throw FileNotFoundException("this file is no longer on the clipboard")
        }
        val folder = folder(checkNotNull(context) { "Android gives a provider its context first" })
        return folder.listFiles()?.firstOrNull { it.name == uri.lastPathSegment }
            ?: throw FileNotFoundException("this picture is no longer on the clipboard")
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0
    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = 0

    internal companion object {
        private fun folder(context: Context) = File(context.cacheDir, "host_clip")

        /** Each picture has an address of its own, because apps remember what they pasted. */
        fun keep(context: Context, png: ByteArray): Uri {
            val folder = folder(context)
            folder.mkdirs()
            folder.listFiles()?.forEach { it.delete() }
            val name = "${System.currentTimeMillis()}.png"
            File(folder, name).writeBytes(png)
            return Uri.parse("content://${authority(context)}/$name")
        }

        /** The same for files, each under a number and its own name. */
        fun lend(context: Context, files: List<File>): List<Uri> {
            val now = System.currentTimeMillis()
            val all = files.withIndex().associate { (index, file) -> "$now-$index" to file }
            lent = all
            return all.map { (number, file) ->
                Uri.Builder().scheme("content").authority(authority(context)).appendPath(number).appendPath(file.name).build()
            }
        }

        fun authority(context: Context) = "${context.packageName}.host.clip"

        fun type(name: String): String =
            MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
                ?: "application/octet-stream"

        @Volatile
        private var lent: Map<String, File> = emptyMap()
    }
}
