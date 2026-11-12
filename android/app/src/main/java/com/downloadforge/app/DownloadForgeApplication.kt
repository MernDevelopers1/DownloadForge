package com.downloadforge.app

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import uniffi.download_jni.AndroidDownloadEngine

class DownloadForgeApplication : Application() {

    lateinit var engine: AndroidDownloadEngine
        private set

    override fun onCreate() {
        super.onCreate()
        instance = this

        // Storage directory for SQLite DB and temporary partial chunks
        val storageDir = filesDir.absolutePath
        engine = AndroidDownloadEngine(storageDir)
        // Lives as long as the process: every finished download is copied to Downloads, whether
        // or not the foreground service or the screen still exist.
        engine.addListener(ExportOnComplete(this))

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

/** Copies each finished download to the public Downloads/DownloadForge folder. */
private class ExportOnComplete(private val context: Context) : uniffi.download_jni.AndroidDownloadListener {
    override fun onProgress(progress: uniffi.download_jni.AndroidJobProgress) {}
    override fun onError(jobId: String, errorCode: String, errorMessage: String) {}
    override fun onComplete(jobId: String, finalPath: String) {
        // A large copy must not hold up the engine's callback thread.
        Thread {
            val file = java.io.File(finalPath)
            if (file.exists()) {
                com.downloadforge.app.storage.DownloadStorageManager.exportToPublicDownloads(context, file, file.name)
            }
        }.start()
    }
}
