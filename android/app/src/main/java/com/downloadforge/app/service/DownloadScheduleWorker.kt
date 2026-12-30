package com.downloadforge.app.service

import android.app.Notification
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.downloadforge.app.DownloadForgeApplication
import kotlinx.coroutines.delay
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress

class DownloadScheduleWorker(
    private val appContext: Context,
    workerParams: WorkerParameters
) : CoroutineWorker(appContext, workerParams) {

    private val recovering get() = inputData.getBoolean(BootRecovery.WORK, false)

    override suspend fun doWork(): Result {
        if (recovering && !com.downloadforge.app.storage.AppSettings.get(appContext).resumeAtBoot.value) {
            return Result.success()
        }
        // Crucial rule for Android 12+: Never start foreground service from background worker!
        // Instead, use setForeground(ForegroundInfo) directly inside the worker.
        android.util.Log.i("ScheduleWorker", "DownloadScheduleWorker doWork started in background. Calling setForeground()...")
        val message = if (recovering) com.downloadforge.app.R.string.boot_recovery else com.downloadforge.app.R.string.notif_scheduled
        val foregroundInfo = createForegroundInfo(appContext.getString(message))
        setForeground(foregroundInfo)
        android.util.Log.i("ScheduleWorker", "setForeground() succeeded without exception.")

        val engine = DownloadForgeApplication.instance.engine

        // Find all queued, paused, or interrupted jobs to download
        val jobs = try {
            engine.listDownloads()
        } catch (e: Exception) {
            android.util.Log.e("ScheduleWorker", "Failed to list downloads: ${e.message}", e)
            return Result.failure()
        }

        // Only jobs the engine saw running at process death qualify after boot.
        // The normal activity can consume these IDs first if the user opens the app.
        val interrupted = if (recovering) engine.takeInterruptedDownloads().toSet() else null
        val candidates = jobs.filter { eligibleJob(it.id, it.status, interrupted) }
        android.util.Log.i("ScheduleWorker", "Found ${candidates.size} queued/paused candidate jobs.")
        if (candidates.isEmpty()) {
            scheduleNext()
            return Result.success()
        }

        val activeJobs = mutableSetOf<String>()

        val listener = object : AndroidDownloadListener {
            override fun onProgress(progress: AndroidJobProgress) {
                if (progress.status !in setOf("downloading", "queued", "probing", "assembling")) {
                    synchronized(activeJobs) {
                        activeJobs.remove(progress.jobId)
                    }
                }
            }

            override fun onError(jobId: String, errorCode: String, errorMessage: String) {
                synchronized(activeJobs) {
                    activeJobs.remove(jobId)
                }
            }

            override fun onComplete(jobId: String, finalPath: String) {
                synchronized(activeJobs) {
                    activeJobs.remove(jobId)
                }
            }
        }

        val listenerId = engine.addListener(listener)
        try {
            for (job in candidates) {
                synchronized(activeJobs) {
                    activeJobs.add(job.id)
                }
                try {
                    engine.startDownload(job.id)
                } catch (e: Exception) {
                    synchronized(activeJobs) {
                        activeJobs.remove(job.id)
                    }
                }
            }

            // Wait until scheduled active jobs finish or worker is stopped
            while (!isStopped) {
                val remaining = synchronized(activeJobs) { activeJobs.size }
                if (remaining == 0) break
                delay(500)
            }

            return Result.success()
        } finally {
            engine.removeListener(listenerId)
            // A run cancelled by a new schedule (REPLACE) must not chain another start.
            if (!isStopped) scheduleNext()
        }
    }

    /** A repeating schedule queues its next start behind this run; a one-off one switches off. */
    private fun scheduleNext() {
        if (recovering) return
        val settings = com.downloadforge.app.storage.AppSettings.get(appContext)
        val s = settings.schedule.value
        if (!s.enabled) return
        if (s.repeats) apply(appContext, s, policy = androidx.work.ExistingWorkPolicy.APPEND_OR_REPLACE)
        else settings.setSchedule(s.copy(enabled = false))
    }

    private fun createForegroundInfo(message: String): ForegroundInfo {
        val notification: Notification = NotificationCompat.Builder(
            appContext,
            DownloadForgeApplication.CHANNEL_DOWNLOADS
        )
            .setSmallIcon(com.downloadforge.app.R.drawable.ic_stat_download)
            .setColor(com.downloadforge.app.ui.theme.DfLightColours.primary.toArgb())
            .setContentTitle(appContext.getString(com.downloadforge.app.R.string.app_name))
            .setContentText(message)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()

        val notificationId = if (recovering) 9002 else NOTIFICATION_ID
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(
                notificationId,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            ForegroundInfo(notificationId, notification)
        }
    }

    companion object {
        const val NOTIFICATION_ID = 9001
        const val WORK_TAG = "downloadforge_scheduled_worker"

        /**
         * Board "MobQueues": start the queue at [QueueSchedule.nextRun], with its charging and
         * network constraints; a disabled schedule cancels the pending start.
         */
        fun apply(
            context: Context,
            s: QueueSchedule,
            now: java.time.LocalDateTime = java.time.LocalDateTime.now(),
            policy: androidx.work.ExistingWorkPolicy = androidx.work.ExistingWorkPolicy.REPLACE,
        ) {
            if (!s.enabled) {
                cancelSchedule(context)
                return
            }
            enqueue(context, java.time.Duration.between(now, s.nextRun(now)).seconds.coerceAtLeast(0), s, policy)
        }

        /** One start of the queue after [delaySeconds], with [s]'s constraints (also the adb test hook). */
        fun enqueue(
            context: Context,
            delaySeconds: Long,
            s: QueueSchedule = QueueSchedule(),
            policy: androidx.work.ExistingWorkPolicy = androidx.work.ExistingWorkPolicy.REPLACE,
        ) {
            val constraints = androidx.work.Constraints.Builder()
                .setRequiredNetworkType(s.networkType)
                .setRequiresCharging(s.whileCharging)
                .build()
            val request = androidx.work.OneTimeWorkRequestBuilder<DownloadScheduleWorker>()
                .setConstraints(constraints)
                .setInitialDelay(delaySeconds, java.util.concurrent.TimeUnit.SECONDS)
                .addTag(WORK_TAG)
                .build()
            androidx.work.WorkManager.getInstance(context).enqueueUniqueWork(WORK_TAG, policy, request)
        }

        fun cancelSchedule(context: Context) {
            androidx.work.WorkManager.getInstance(context).cancelUniqueWork(WORK_TAG)
        }
    }
}

