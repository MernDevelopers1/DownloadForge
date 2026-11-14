package com.downloadforge.app.storage

import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

object DownloadStorageManager {

    private const val PREFS_NAME = "downloadforge_settings"
    private const val KEY_DOWNLOAD_DIR = "custom_download_dir"
    private const val KEY_DEFAULT_CONNS = "default_connections"
    private const val KEY_SCHEDULE_DELAY_MINS = "schedule_delay_mins"

    /**
     * Returns the target directory for writing downloads directly.
     * Writes straight to public Downloads/DownloadForge without duplicating storage space.
     */
    fun getDownloadDirectory(context: Context): File {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val customPath = prefs.getString(KEY_DOWNLOAD_DIR, null)
        if (!customPath.isNullOrBlank()) {
            val customDir = File(customPath)
            if (customDir.exists() || customDir.mkdirs()) {
                return customDir
            }
        }

        // Public Download/DownloadForge folder
        val publicDir = File(
            Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
            "DownloadForge"
        )
        if (publicDir.exists() || publicDir.mkdirs()) {
            return publicDir
        }

        // Fallback to app external files dir if public root is inaccessible
        val extDir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)
        if (extDir != null && (extDir.exists() || extDir.mkdirs())) {
            return extDir
        }

        // Fallback to internal storage
        return context.filesDir.resolve("downloads").apply { mkdirs() }
    }

    fun setDownloadDirectory(context: Context, path: String) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_DOWNLOAD_DIR, path)
            .apply()
    }

    fun getDefaultConnections(context: Context): Int {
        return context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getInt(KEY_DEFAULT_CONNS, 8)
    }

    fun setDefaultConnections(context: Context, connections: Int) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putInt(KEY_DEFAULT_CONNS, connections.coerceIn(1, 32))
            .apply()
    }

    fun getScheduleDelayMinutes(context: Context): Int {
        return context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getInt(KEY_SCHEDULE_DELAY_MINS, 15)
    }

    fun setScheduleDelayMinutes(context: Context, minutes: Int) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putInt(KEY_SCHEDULE_DELAY_MINS, minutes.coerceAtLeast(1))
            .apply()
    }

    /**
     * Indexes a completed download into MediaStore / system files provider.
     */
    fun registerCompletedFile(context: Context, file: File) {
        if (!file.exists()) return
        MediaScannerConnection.scanFile(
            context,
            arrayOf(file.absolutePath),
            arrayOf(getMimeType(file.name)),
            null
        )
    }

    fun openFile(context: Context, file: File) {
        try {
            val uri = androidx.core.content.FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                file
            )
            val intent = android.content.Intent(android.content.Intent.ACTION_VIEW).apply {
                setDataAndType(uri, getMimeType(file.name))
                addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
        } catch (_: Exception) {
            android.widget.Toast.makeText(context, "No app found to open ${file.name}", android.widget.Toast.LENGTH_SHORT).show()
        }
    }

    fun shareFile(context: Context, file: File) {
        try {
            val uri = androidx.core.content.FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                file
            )
            val intent = android.content.Intent(android.content.Intent.ACTION_SEND).apply {
                type = getMimeType(file.name)
                putExtra(android.content.Intent.EXTRA_STREAM, uri)
                addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = android.content.Intent.createChooser(intent, "Share ${file.name}").apply {
                addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(chooser)
        } catch (e: Exception) {
            android.widget.Toast.makeText(context, "Failed to share: ${e.message}", android.widget.Toast.LENGTH_SHORT).show()
        }
    }

    /**
     * Deletes the public file and its MediaStore index by filename when "remove with file" is chosen.
     */
    fun deletePublicDownload(context: Context, fileName: String) {
        val dir = getDownloadDirectory(context)
        val file = File(dir, fileName)
        deletePublicDownload(context, file)
    }

    /**
     * Deletes the public file and its MediaStore index when "remove with file" is chosen.
     */
    fun deletePublicDownload(context: Context, file: File) {
        if (file.exists()) {
            file.delete()
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            try {
                val resolver = context.contentResolver
                val uri = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
                val selection = "${MediaStore.MediaColumns.DISPLAY_NAME} = ?"
                val selectionArgs = arrayOf(file.name)
                resolver.delete(uri, selection, selectionArgs)
            } catch (_: Exception) {}
        }
    }

    /**
     * Legacy / fallback export function if needed.
     */
    fun exportToPublicDownloads(context: Context, sourceFile: File, displayName: String): Uri? {
        if (!sourceFile.exists()) return null

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val resolver = context.contentResolver
            val contentValues = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, displayName)
                put(MediaStore.MediaColumns.MIME_TYPE, getMimeType(displayName))
                put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/DownloadForge")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }

            val collection = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            val uri = resolver.insert(collection, contentValues) ?: return null

            try {
                resolver.openOutputStream(uri)?.use { out ->
                    FileInputStream(sourceFile).use { input ->
                        input.copyTo(out)
                    }
                }
                contentValues.clear()
                contentValues.put(MediaStore.MediaColumns.IS_PENDING, 0)
                resolver.update(uri, contentValues, null, null)
                return uri
            } catch (e: Exception) {
                resolver.delete(uri, null, null)
                return null
            }
        } else {
            val publicDir = File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
                "DownloadForge"
            )
            if (!publicDir.exists()) publicDir.mkdirs()
            val destFile = File(publicDir, displayName)
            FileInputStream(sourceFile).use { input ->
                FileOutputStream(destFile).use { output ->
                    input.copyTo(output)
                }
            }
            registerCompletedFile(context, destFile)
            return Uri.fromFile(destFile)
        }
    }

    private fun getMimeType(fileName: String): String {
        val ext = fileName.substringAfterLast('.', "").lowercase()
        return when (ext) {
            "zip" -> "application/zip"
            "tar", "gz" -> "application/x-tar"
            "mp4" -> "video/mp4"
            "mkv" -> "video/x-matroska"
            "mp3" -> "audio/mpeg"
            "pdf" -> "application/pdf"
            "apk" -> "application/vnd.android.package-archive"
            "iso" -> "application/x-iso9660-image"
            "jpg", "jpeg" -> "image/jpeg"
            "png" -> "image/png"
            else -> "application/octet-stream"
        }
    }
}
