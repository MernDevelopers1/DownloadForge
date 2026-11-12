package com.downloadforge.app.service

import android.app.Notification
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.downloadforge.app.DownloadForgeApplication
import kotlinx.coroutines.delay
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.util.concurrent.atomic.AtomicBoolean

class DownloadScheduleWorker(
    private val appContext: Context,
    workerParams: WorkerParameters
) : CoroutineWorker(appContext, workerParams) {

    override suspend fun doWork(): Result {
        // Crucial rule for Android 12+: Never start foreground service from background worker!
        // Instead, use setForeground(ForegroundInfo) directly inside the worker.
        android.util.Log.i("ScheduleWorker", "DownloadScheduleWorker doWork started in background. Calling setForeground()...")
        val foregroundInfo = createForegroundInfo("Running scheduled downloads…")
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

        val candidates = jobs.filter { it.status == "queued" || it.status == "paused" }
        android.util.Log.i("ScheduleWorker", "Found ${candidates.size} queued/paused candidate jobs.")
        if (candidates.isEmpty()) {
            return Result.success()
        }

        val activeJobs = mutableSetOf<String>()

        val listener = object : AndroidDownloadListener {
            override fun onProgress(progress: AndroidJobProgress) {
                if (progress.status != "downloading" && progress.status != "queued" && progress.status != "probing") {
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
        }
    }

    private fun createForegroundInfo(message: String): ForegroundInfo {
        val notification: Notification = NotificationCompat.Builder(
            appContext,
            DownloadForgeApplication.CHANNEL_DOWNLOADS
        )
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("DownloadForge Schedule")
            .setContentText(message)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()

        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            ForegroundInfo(NOTIFICATION_ID, notification)
        }
    }

    companion object {
        const val NOTIFICATION_ID = 9001
        const val WORK_TAG = "downloadforge_scheduled_worker"

        fun schedule(context: Context, delaySeconds: Long) {
            val constraints = androidx.work.Constraints.Builder()
                .setRequiredNetworkType(androidx.work.NetworkType.CONNECTED)
                .build()

            val request = androidx.work.OneTimeWorkRequestBuilder<DownloadScheduleWorker>()
                .setConstraints(constraints)
                .setInitialDelay(delaySeconds, java.util.concurrent.TimeUnit.SECONDS)
                .addTag(WORK_TAG)
                .build()

            androidx.work.WorkManager.getInstance(context).enqueueUniqueWork(
                WORK_TAG,
                androidx.work.ExistingWorkPolicy.REPLACE,
                request
            )
        }

        fun cancelSchedule(context: Context) {
            androidx.work.WorkManager.getInstance(context).cancelUniqueWork(WORK_TAG)
        }
    }
}

