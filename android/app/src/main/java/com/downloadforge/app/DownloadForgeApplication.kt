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

        com.downloadforge.app.extractor.FileCategories.enabled = {
            com.downloadforge.app.storage.AppSettings.get(this).sortIntoFolders.value
        }
        // The speed limit is a saved setting now (Phase 13), so it survives a restart.
        val limit = com.downloadforge.app.storage.AppSettings.get(this).speedLimitKbps.value
        if (limit > 0) engine.setGlobalSpeedLimit(limit.toULong())
        // How many downloads run at once; the rest wait as queued (user request 2026-11-27).
        engine.setMaxParallelDownloads(com.downloadforge.app.storage.AppSettings.get(this).maxParallel.value.toUInt())

        createNotificationChannels()

        // Lives as long as the process: registers finished files, posts the finished/failed
        // notifications and keeps the widgets current.
        engine.addListener(AppListener(this))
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
                getString(R.string.channel_active),
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                setShowBadge(false)
            }
            val finished = NotificationChannel(
                CHANNEL_FINISHED,
                getString(R.string.channel_finished),
                NotificationManager.IMPORTANCE_DEFAULT
            )
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            manager.createNotificationChannel(channel)
            manager.createNotificationChannel(finished)
        }
    }

    companion object {
        const val CHANNEL_DOWNLOADS = "downloadforge_downloads"
        const val CHANNEL_FINISHED = "downloadforge_finished"

        lateinit var instance: DownloadForgeApplication
            private set
    }
}

/**
 * The process-wide listener: registers completed files with MediaStore, posts "Download complete"
 * and "Download failed" (board "MobNotification") and refreshes the widgets (board "MobWidget").
 */
private class AppListener(private val context: Context) : AndroidDownloadListener {
    private val wasRunning = java.util.Collections.newSetFromMap(java.util.concurrent.ConcurrentHashMap<String, Boolean>())

    override fun onProgress(progress: AndroidJobProgress) {
        com.downloadforge.app.service.LiveProgress.update(progress)
        val first = wasRunning.add(progress.jobId)
        if (first) com.downloadforge.app.service.FinishedNotifier.clear(context, progress.jobId)
        if (progress.status == "paused" || progress.status == "complete") wasRunning.remove(progress.jobId)
        com.downloadforge.app.widget.WidgetUpdater.request(context, force = first || progress.status == "paused")
    }

    override fun onError(jobId: String, errorCode: String, errorMessage: String) {
        com.downloadforge.app.service.LiveProgress.remove(jobId)
        wasRunning.remove(jobId)
        val name = try {
            DownloadForgeApplication.instance.engine.getJobProgress(jobId)?.filename
        } catch (e: Exception) {
            null
        } ?: jobId
        com.downloadforge.app.service.FinishedNotifier.failed(context, jobId, name, errorMessage)
        com.downloadforge.app.widget.WidgetUpdater.request(context, force = true)
    }

    override fun onComplete(jobId: String, finalPath: String) {
        com.downloadforge.app.service.LiveProgress.remove(jobId)
        wasRunning.remove(jobId)
        val file = File(finalPath)
        if (file.exists()) {
            com.downloadforge.app.storage.DownloadStorageManager.registerCompletedFile(context, file)
        }
        com.downloadforge.app.service.FinishedNotifier.complete(context, jobId, finalPath)
        com.downloadforge.app.widget.WidgetUpdater.request(context, force = true)
    }
}
