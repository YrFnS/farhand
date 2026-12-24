package com.yrfns.farhand.files

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import java.io.File
import java.io.IOException

/** Moves received files from this app's folder to Downloads/farhand, where every app finds them. */
class Inbox(private val context: Context) {
    private val resolver = context.contentResolver

    /** Files Android gave no better type for. */
    fun type(name: String): String =
        MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
            ?: "application/octet-stream"

    /**
     * Call off the main thread. `file` may be a folder. Returns where the file now is, or null
     * when it wasn't one of ours or was a folder. Throws only [IOException].
     */
    fun move(root: String, file: File): Uri? = moving { moveAll(root, file) }

    private fun moveAll(root: String, file: File): Uri? {
        if (!file.isDirectory) return moveOne(root, file)
        file.walkBottomUp().forEach { if (it.isFile) moveOne(root, it) else it.delete() }
        return null
    }

    private fun moveOne(root: String, file: File): Uri? {
        val folder = publicFolder(root, file.path) ?: return null
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.MIME_TYPE, type(file.name))
            put(RELATIVE_PATH, folder)
            put(IS_PENDING, 1)
        }
        // Android puts a number behind the name when it is taken, so nothing is replaced.
        val uri = resolver.insert(DOWNLOADS, values) ?: throw IOException("Android refused a place in Downloads")
        moving(undo = { resolver.delete(uri, null, null) }) {
            val output = resolver.openOutputStream(uri) ?: throw IOException("Android refused to open the new file")
            output.use { to -> file.inputStream().use { it.copyTo(to, 256 * 1024) } }
            resolver.update(uri, ContentValues().apply { put(IS_PENDING, 0) }, null, null)
        }
        file.delete()
        return uri
    }

    private companion object {
        /** `MediaStore.Downloads` on the phone's own storage. */
        val DOWNLOADS: Uri = Uri.parse("content://media/external_primary/downloads")
        const val RELATIVE_PATH = "relative_path"
        const val IS_PENDING = "is_pending"
    }
}
