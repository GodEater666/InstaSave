package com.instasave.storage

import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.documentfile.provider.DocumentFile
import java.io.File

/**
 * Сохранение готового файла в общую галерею или в выбранную SAF-папку.
 *
 * * API ≥ 29 — через MediaStore (`Movies/InstaSave/`), Scoped Storage.
 * * API < 29 — прямая запись в `Movies/InstaSave/` + MediaScanner.
 * * Пользовательский путь — через SAF (DocumentFile).
 */
object MediaStoreSaver {

    const val SUBDIR = "InstaSave"

    /** Сохранить в общую коллекцию Movies/InstaSave. Возвращает Uri. */
    fun saveToMediaStore(context: Context, source: File, displayName: String): Uri {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            saveScoped(context, source, displayName)
        } else {
            saveLegacy(context, source, displayName)
        }
    }

    /** Сохранить в выбранную пользователем SAF-папку ([treeUri]). */
    fun saveToTree(
        context: Context,
        treeUri: Uri,
        source: File,
        displayName: String,
    ): Uri? {
        val dir = DocumentFile.fromTreeUri(context, treeUri) ?: return null
        val mime = "video/mp4"
        val doc = dir.createFile(mime, displayName) ?: return null
        context.contentResolver.openOutputStream(doc.uri)?.use { out ->
            source.inputStream().use { it.copyTo(out) }
        } ?: return null
        return doc.uri
    }

    private fun saveScoped(context: Context, source: File, displayName: String): Uri {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Video.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Video.Media.MIME_TYPE, "video/mp4")
            put(MediaStore.Video.Media.RELATIVE_PATH, "${Environment.DIRECTORY_MOVIES}/$SUBDIR")
            put(MediaStore.Video.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, values)
            ?: error("Не удалось создать запись в MediaStore")

        resolver.openOutputStream(uri)?.use { out ->
            source.inputStream().use { it.copyTo(out) }
        }

        values.clear()
        values.put(MediaStore.Video.Media.IS_PENDING, 0)
        resolver.update(uri, values, null, null)
        return uri
    }

    @Suppress("DEPRECATION")
    private fun saveLegacy(context: Context, source: File, displayName: String): Uri {
        val dir = File(
            Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MOVIES),
            SUBDIR,
        )
        dir.mkdirs()
        val dest = File(dir, displayName)
        source.copyTo(dest, overwrite = true)
        MediaScannerConnection.scanFile(
            context,
            arrayOf(dest.absolutePath),
            arrayOf("video/mp4"),
            null,
        )
        return Uri.fromFile(dest)
    }
}
