package com.downloadforge.app.worker

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.service.DownloadForegroundService

class DownloadQueueWorker(
    appContext: Context,
    workerParams: WorkerParameters
) : CoroutineWorker(appContext, workerParams) {

    override suspend fun doWork(): Result {
        val engine = DownloadForgeApplication.instance.engine
        val downloads = try {
            engine.listDownloads()
        } catch (e: Exception) {
            return Result.failure()
        }

        // Start queued downloads
        val queuedJobs = downloads.filter { it.status == "queued" || it.status == "paused" }
        for (job in queuedJobs) {
            DownloadForegroundService.start(applicationContext, job.id)
        }

        return Result.success()
    }

    companion object {
        const val WORK_NAME = "downloadforge_queue_scheduler"
    }
}
