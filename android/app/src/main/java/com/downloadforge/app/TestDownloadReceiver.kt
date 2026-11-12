package com.downloadforge.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import com.downloadforge.app.service.DownloadForegroundService
import com.downloadforge.app.service.DownloadScheduleWorker

class TestDownloadReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            "com.downloadforge.app.TEST_DOWNLOAD" -> {
                val url = intent.getStringExtra("url") ?: return
                val filename = intent.getStringExtra("filename")
                val connections = intent.getIntExtra("connections", 4)
                val isPublicOnly = intent.getBooleanExtra("is_public_only", false)
                val autoStart = intent.getBooleanExtra("auto_start", true)
                val destDir = context.filesDir.resolve("downloads").apply { mkdirs() }.absolutePath

                val engine = DownloadForgeApplication.instance.engine
                Thread {
                    try {
                        val jobId = engine.addDownload(
                            url = url,
                            filename = filename,
                            directory = destDir,
                            connections = connections.toUInt(),
                            isPublicOnly = isPublicOnly
                        )
                        if (autoStart) {
                            DownloadForegroundService.start(context, jobId)
                            Log.i("TestReceiver", "Started test download job $jobId for $url")
                        } else {
                            Log.i("TestReceiver", "Enqueued test download job $jobId for $url (autoStart=false)")
                        }
                    } catch (e: Exception) {
                        Log.e("TestReceiver", "Failed to process test download: ${e.message}", e)
                    }
                }.start()
            }
            "com.downloadforge.app.TEST_SCHEDULE" -> {
                val delaySeconds = intent.getLongExtra("delay_seconds", 5L)
                DownloadScheduleWorker.schedule(context, delaySeconds)
                Log.i("TestReceiver", "Scheduled DownloadScheduleWorker with delay $delaySeconds s")
            }
        }
    }
}

