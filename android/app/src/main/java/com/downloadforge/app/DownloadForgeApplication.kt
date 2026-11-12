package com.downloadforge.app

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import android.util.Log
import com.yausername.youtubedl_android.YoutubeDL
import com.downloadforge.app.extractor.MediaExtractor
import uniffi.download_jni.AndroidDownloadEngine
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.io.File

class DownloadForgeApplication : Application() {

    lateinit var engine: AndroidDownloadEngine
        private set

    override fun onCreate() {
        super.onCreate()
        instance = this

        // Initialize YoutubeDL Android extraction engine (P11-0) and FFmpeg merging runtime (P12-0)
        try {
            YoutubeDL.getInstance().init(this)
            com.yausername.ffmpeg.FFmpeg.getInstance().init(this)
        } catch (e: Exception) {
            Log.e("DownloadForge", "Failed to initialize YoutubeDL/FFmpeg: ${e.message}")
        }

        MediaExtractor.cookiesFile = CookieLoginActivity.cookiesFile(this)
        try {
            com.downloadforge.app.service.YtDlpUpdateWorker.schedule(this)
        } catch (e: Exception) {
            Log.e("DownloadForge", "Could not schedule yt-dlp updates: ${e.message}")
        }

        // Storage directory for SQLite DB and temporary partial chunks
        val storageDir = filesDir.absolutePath
        engine = AndroidDownloadEngine(storageDir)

        // Lives as long as the process: registers every finished download with MediaStore/SAF
        engine.addListener(RegisterOnComplete(this))

        createNotificationChannels()
    }

    /** Restarts, once, the downloads that were running when the process was killed. */
    fun resumeInterrupted(context: Context): Int {
        val ids = engine.takeInterruptedDownloads()
        for (id in ids) {
            com.downloadforge.app.service.DownloadForegroundService.start(context, id)
        }
        return ids.size
    }

    private fun createNotificationChannels() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_DOWNLOADS,
                "Active Downloads",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "DownloadForge Active Downloads"
                setShowBadge(false)
            }
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            manager.createNotificationChannel(channel)
        }
    }

    companion object {
        const val CHANNEL_DOWNLOADS = "downloadforge_downloads"

        lateinit var instance: DownloadForgeApplication
            private set
    }
}

/** Registers completed files directly with MediaStore/SAF without copying. */
private class RegisterOnComplete(private val context: Context) : AndroidDownloadListener {
    override fun onProgress(progress: AndroidJobProgress) {}
    override fun onError(jobId: String, errorCode: String, errorMessage: String) {}
    override fun onComplete(jobId: String, finalPath: String) {
        val file = File(finalPath)
        if (file.exists()) {
            com.downloadforge.app.storage.DownloadStorageManager.registerCompletedFile(context, file)
        }
    }
}
