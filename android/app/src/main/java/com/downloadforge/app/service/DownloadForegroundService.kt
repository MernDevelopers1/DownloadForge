package com.downloadforge.app.service

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.ui.MainActivity
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.util.concurrent.ConcurrentHashMap

class DownloadForegroundService : Service(), AndroidDownloadListener {

    private val activeJobs = ConcurrentHashMap<String, AndroidJobProgress>()
    private var listenerId: ULong? = null

    override fun onCreate() {
        super.onCreate()
        // One of several listeners: the screen listens too (Phase 10 review).
        listenerId = DownloadForgeApplication.instance.engine.addListener(this)
    }

    override fun onDestroy() {
        listenerId?.let { DownloadForgeApplication.instance.engine.removeListener(it) }
        listenerId = null
        super.onDestroy()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // startForegroundService() requires startForeground() within seconds, whatever happens
        // next; waiting for the first progress event crashed the app (Phase 10 review, on a phone).
        goForeground(buildNotification(activeJobs.values.toList().ifEmpty { null }))

        val action = intent?.action
        val jobId = intent?.getStringExtra(EXTRA_JOB_ID)

        when (action) {
            null -> {
                // Restarted by Android after the process was killed (START_STICKY).
                if (DownloadForgeApplication.instance.resumeInterrupted(this) == 0) {
                    updateOrStopForeground()
                }
            }
            ACTION_START -> {
                jobId?.let { id ->
                    try {
                        DownloadForgeApplication.instance.engine.startDownload(id)
                        activeJobs[id] = placeholder(id)
                    } catch (e: Exception) {
                        e.printStackTrace()
                    }
                }
                updateOrStopForeground()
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
                    // Removal waits for the native writer to stop and flush. Never block main.
                    androidx.core.content.ContextCompat.getMainExecutor(this).let { main ->
                        java.util.concurrent.ForkJoinPool.commonPool().execute {
                            val removed = runCatching {
                                DownloadForgeApplication.instance.engine.removeDownload(id, false)
                            }.isSuccess
                            main.execute {
                                if (removed) activeJobs.remove(id)
                                if (listenerId != null) updateOrStopForeground()
                            }
                        }
                    }
                }
            }
        }

        return START_STICKY
    }

    private fun placeholder(id: String) = AndroidJobProgress(
        jobId = id, status = "downloading", totalBytes = 0uL, downloadedBytes = 0uL,
        speedBytesPerSec = 0uL, percent = 0.0, filename = getString(com.downloadforge.app.R.string.notif_preparing),
        finalPath = null, errorCode = null, errorMessage = null, segments = emptyList()
    )

    private fun goForeground(notification: Notification) {
        ServiceCompat.startForeground(
            this,
            NOTIFICATION_ID,
            notification,
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
        )
    }

    override fun onProgress(progress: AndroidJobProgress) {
        // A pause from the screen reaches the service only as a "paused" event: drop the job, and
        // stop the service when nothing is left (Phase 10 review).
        if (progress.status !in setOf("queued", "probing", "downloading", "assembling")) {
            activeJobs.remove(progress.jobId)
            updateOrStopForeground()
            return
        }
        activeJobs[progress.jobId] = progress
        updateNotification()
    }

    override fun onComplete(jobId: String, finalPath: String) {
        // The copy to Downloads is done by the application's listener: this service may already
        // have stopped on the final "complete" progress event (Phase 10 review, on a phone).
        activeJobs.remove(jobId)
        updateOrStopForeground()
    }

    override fun onError(jobId: String, errorCode: String, errorMessage: String) {
        activeJobs.remove(jobId)
        updateOrStopForeground()
    }

    private fun updateOrStopForeground() {
        if (activeJobs.isEmpty()) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        } else {
            updateNotification()
        }
    }

    private fun updateNotification() {
        if (activeJobs.isEmpty()) return
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
        manager.notify(NOTIFICATION_ID, buildNotification(activeJobs.values.toList()))
    }

    /**
     * Board "MobNotification": the total speed (or the file when "Show speed in notification" is
     * off), the fastest file with its percentage, a progress bar, and Pause all | Cancel | Open.
     */
    private fun buildNotification(jobs: List<AndroidJobProgress>?): Notification {
        val accent = com.downloadforge.app.ui.theme.DfLightColours.primary.toArgb()
        val openPending = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val summary = jobs?.let { NotificationModel.progress(it) }
        val builder = NotificationCompat.Builder(this, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(com.downloadforge.app.R.drawable.ic_stat_download)
            .setColor(accent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openPending)
            .setPriority(NotificationCompat.PRIORITY_LOW)
        if (summary == null) {
            return builder.setContentTitle(getString(com.downloadforge.app.R.string.app_name))
                .setContentText(getString(com.downloadforge.app.R.string.notif_preparing))
                .setProgress(0, 0, true)
                .build()
        }
        val showSpeed = com.downloadforge.app.storage.AppSettings.get(this).showSpeedInNotification.value
        val title = if (showSpeed) summary.speedText else summary.name
        val text = getString(com.downloadforge.app.R.string.notif_file_percent, if (showSpeed) summary.name else summary.sizeText, summary.percent)
        if (summary.count > 1) builder.setSubText(resources.getQuantityString(com.downloadforge.app.R.plurals.notif_n_downloads, summary.count, summary.count))

        val pauseAll = PendingIntent.getBroadcast(
            this, 1, ControlReceiver.pauseAllIntent(this),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val cancelIntent = Intent(this, DownloadForegroundService::class.java).apply {
            action = ACTION_CANCEL
            putExtra(EXTRA_JOB_ID, summary.jobId)
        }
        val pendingCancel = PendingIntent.getService(
            this, 2, cancelIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return builder
            .setContentTitle(title)
            .setContentText(text)
            .setProgress(100, summary.percent, summary.indeterminate)
            .addAction(0, getString(com.downloadforge.app.R.string.notif_pause_all), pauseAll)
            .addAction(0, getString(com.downloadforge.app.R.string.action_cancel), pendingCancel)
            .addAction(0, getString(com.downloadforge.app.R.string.action_open), openPending)
            .build()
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
            context.startForegroundService(intent)
        }
    }
}
