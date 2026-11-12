package com.downloadforge.app.service

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.storage.DownloadStorageManager
import com.downloadforge.app.ui.MainActivity
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.io.File
import java.util.concurrent.ConcurrentHashMap

class DownloadForegroundService : Service(), AndroidDownloadListener {

    private val activeJobs = ConcurrentHashMap<String, AndroidJobProgress>()

    override fun onCreate() {
        super.onCreate()
        DownloadForgeApplication.instance.engine.setListener(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        val jobId = intent?.getStringExtra(EXTRA_JOB_ID)

        when (action) {
            ACTION_START -> {
                jobId?.let { id ->
                    try {
                        DownloadForgeApplication.instance.engine.startDownload(id)
                    } catch (e: Exception) {
                        e.printStackTrace()
                    }
                }
            }
            ACTION_PAUSE -> {
                jobId?.let { id ->
                    try {
                        DownloadForgeApplication.instance.engine.pauseDownload(id)
                        activeJobs.remove(id)
                        updateOrStopForeground()
                    } catch (e: Exception) {
                        e.printStackTrace()
                    }
                }
            }
            ACTION_CANCEL -> {
                jobId?.let { id ->
                    try {
                        DownloadForgeApplication.instance.engine.removeDownload(id, true)
                        activeJobs.remove(id)
                        updateOrStopForeground()
                    } catch (e: Exception) {
                        e.printStackTrace()
                    }
                }
            }
        }

        return START_NOT_STICKY
    }

    override fun onProgress(progress: AndroidJobProgress) {
        activeJobs[progress.jobId] = progress
        updateNotification()
    }

    override fun onComplete(jobId: String, finalPath: String) {
        val completedJob = activeJobs.remove(jobId)
        val file = File(finalPath)
        if (file.exists()) {
            DownloadStorageManager.exportToPublicDownloads(this, file, file.name)
        }
        updateOrStopForeground()
    }

    override fun onError(jobId: String, errorCode: String, errorMessage: String) {
        activeJobs.remove(jobId)
        updateOrStopForeground()
    }

    private fun updateOrStopForeground() {
        if (activeJobs.isEmpty()) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
            stopSelf()
        } else {
            updateNotification()
        }
    }

    private fun updateNotification() {
        val job = activeJobs.values.firstOrNull() ?: return
        val totalMb = job.totalBytes.toLong().toDouble() / (1024 * 1024)
        val downloadedMb = job.downloadedBytes.toLong().toDouble() / (1024 * 1024)
        val speedKb = (job.speedBytesPerSec / 1024uL).toLong()

        val contentText = if (totalMb > 0) {
            String.format("%.1f / %.1f MB (%.1f%%) • %d KB/s", downloadedMb, totalMb, job.percent, speedKb)
        } else {
            String.format("%.1f MB • %d KB/s", downloadedMb, speedKb)
        }

        val openIntent = Intent(this, MainActivity::class.java)
        val pendingOpen = PendingIntent.getActivity(
            this, 0, openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val pauseIntent = Intent(this, DownloadForegroundService::class.java).apply {
            action = ACTION_PAUSE
            putExtra(EXTRA_JOB_ID, job.jobId)
        }
        val pendingPause = PendingIntent.getService(
            this, 1, pauseIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val cancelIntent = Intent(this, DownloadForegroundService::class.java).apply {
            action = ACTION_CANCEL
            putExtra(EXTRA_JOB_ID, job.jobId)
        }
        val pendingCancel = PendingIntent.getService(
            this, 2, cancelIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val isIndeterminate = job.totalBytes == 0uL
        val notification = NotificationCompat.Builder(this, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(job.filename)
            .setContentText(contentText)
            .setProgress(100, job.percent.toInt(), isIndeterminate)
            .setOngoing(true)
            .setContentIntent(pendingOpen)
            .addAction(android.R.drawable.ic_media_pause, "Pause", pendingPause)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Cancel", pendingCancel)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()

        startForeground(NOTIFICATION_ID, notification)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val NOTIFICATION_ID = 1001
        const val ACTION_START = "com.downloadforge.app.action.START"
        const val ACTION_PAUSE = "com.downloadforge.app.action.PAUSE"
        const val ACTION_CANCEL = "com.downloadforge.app.action.CANCEL"
        const val EXTRA_JOB_ID = "extra_job_id"

        fun start(context: Context, jobId: String) {
            val intent = Intent(context, DownloadForegroundService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_JOB_ID, jobId)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }
    }
}
