package com.downloadforge.app.service

import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.extractor.DownloadRouter
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.extractor.PlaylistBatch
import com.downloadforge.app.extractor.PlaylistOptions
import java.io.File
import java.util.UUID

/**
 * Runs a confirmed playlist batch (P12F-1) in WorkManager, not in a screen's memory: each entry is
 * looked up when its turn comes (stream URLs expire), its quality picked by the user's rule, and
 * handed to the engine or to yt-dlp. A cursor saved after each entry lets a batch interrupted by
 * process death continue with the next entry instead of starting over.
 */
class PlaylistBatchWorker(private val appContext: Context, params: WorkerParameters) :
    CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result {
        val path = inputData.getString(KEY_FILE) ?: return Result.failure()
        val file = File(path)
        val batch = try { PlaylistBatch.decode(file.readText()) } catch (e: Exception) { return Result.failure() }
        val prefs = appContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val cursorKey = "cursor:" + file.name
        val notifyId = NOTIFICATION_BASE + (file.name.hashCode() and 0xFFF)
        setForeground(foregroundInfo(notifyId, "Playlist \"${batch.title}\": preparing…"))
        val nm = appContext.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        File(batch.directory).mkdirs()

        val done = PlaylistBatch.Summary(prefs.getInt("$cursorKey:ok", 0), prefs.getInt("$cursorKey:skip", 0))
        val summary = PlaylistBatch.run(batch, prefs.getInt(cursorKey, 0), done, process = { item ->
            nm.notify(notifyId, notification("Playlist \"${batch.title}\": ${item.name}"))
            val probe = MediaExtractor.probe(item.url, appContext)
            val option = probe?.let { PlaylistOptions.selectQualityOption(batch.rule, it.options) }
            if (probe == null || option == null) {
                false
            } else {
                val outcome = DownloadRouter.download(
                    appContext, probe, option, item.name, batch.directory,
                    batch.connections.toUInt(), batch.publicOnly, sortByType = false
                )
                val ids = (outcome as? DownloadRouter.Outcome.EngineJob)?.jobIds
                if (batch.startNow) ids?.forEach { DownloadForegroundService.start(appContext, it) }
                outcome !is DownloadRouter.Outcome.Failed
            }
        }, save = { next, s ->
            prefs.edit().putInt(cursorKey, next).putInt("$cursorKey:ok", s.downloaded)
                .putInt("$cursorKey:skip", s.skipped).commit()
        })

        prefs.edit().remove(cursorKey).remove("$cursorKey:ok").remove("$cursorKey:skip").apply()
        file.delete()
        nm.notify(notifyId + 1, NotificationCompat.Builder(appContext, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("Playlist \"${batch.title}\"")
            .setContentText("${summary.downloaded} downloaded, ${summary.skipped} skipped")
            .setAutoCancel(true).build())
        return Result.success()
    }

    private fun notification(text: String) =
        NotificationCompat.Builder(appContext, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("DownloadForge")
            .setContentText(text)
            .setProgress(0, 0, true)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()

    private fun foregroundInfo(notifyId: Int, text: String): ForegroundInfo =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(notifyId, notification(text), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(notifyId, notification(text))
        }

    companion object {
        const val KEY_FILE = "batch_file"
        const val TAG = "downloadforge_playlist"
        private const val PREFS = "downloadforge_playlists"
        private const val NOTIFICATION_BASE = 14000

        /** Writes [batch] to the app's files and starts it; returns the file. */
        fun enqueue(context: Context, batch: PlaylistBatch): File {
            val dir = File(context.filesDir, "playlists").apply { mkdirs() }
            val file = File(dir, UUID.randomUUID().toString() + ".batch")
            file.writeText(batch.encode())
            val request = OneTimeWorkRequestBuilder<PlaylistBatchWorker>()
                .setInputData(workDataOf(KEY_FILE to file.absolutePath))
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .addTag(TAG)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork("playlist:" + file.name, ExistingWorkPolicy.KEEP, request)
            return file
        }
    }
}
