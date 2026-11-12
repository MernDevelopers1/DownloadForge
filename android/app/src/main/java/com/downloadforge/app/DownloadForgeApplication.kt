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

        createNotificationChannels()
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
