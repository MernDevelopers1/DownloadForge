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
            // A restart must never replay a row whose cursor failed to reach disk.
            val saved = prefs.edit().putInt(cursorKey, next).putInt("$cursorKey:ok", s.downloaded)
                .putInt("$cursorKey:skip", s.skipped).commit()
            check(saved) { "Could not save playlist progress" }
            // The list's pending rows follow the cursor.
            setProgressAsync(workDataOf(KEY_CURSOR to next))
        }, cancelled = { i -> i in cancelled(prefs, file.name) })

        prefs.edit().remove(cursorKey).remove("$cursorKey:ok").remove("$cursorKey:skip")
            .remove(CANCEL_PREFIX + file.name).apply()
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
        private const val KEY_CURSOR = "cursor"
        private const val CANCEL_PREFIX = "cancel:"
        const val TAG = "downloadforge_playlist"
        private const val PREFS = "downloadforge_playlists"
        private const val NOTIFICATION_BASE = 14000

        private fun cancelled(prefs: android.content.SharedPreferences, file: String): Set<Int> =
            prefs.getStringSet(CANCEL_PREFIX + file, emptySet()).orEmpty().mapNotNull { it.toIntOrNull() }.toSet()

        /**
         * Every entry of every unfinished batch that is not handed over yet, in playlist order
         * (user request 2026-11-27: the whole playlist shows in the list at once).
         */
        fun pending(context: Context): List<uniffi.download_jni.AndroidJobSummary> {
            val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            return File(context.filesDir, "playlists").listFiles { f -> f.name.endsWith(".batch") }.orEmpty()
                .sortedBy { it.lastModified() }
                .flatMap { f ->
                    val batch = runCatching { PlaylistBatch.decode(f.readText()) }.getOrNull() ?: return@flatMap emptyList()
                    com.downloadforge.app.ui.model.PlaylistPending.summaries(
                        f.name, batch, prefs.getInt("cursor:" + f.name, 0), cancelled(prefs, f.name)
                    )
                }
        }

        /** The user took a pending entry off the list: it is skipped when its turn comes. */
        @Synchronized
        fun cancelEntry(context: Context, file: String, index: Int) {
            val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            val set = cancelled(prefs, file).map { it.toString() }.toSet() + index.toString()
            prefs.edit().putStringSet(CANCEL_PREFIX + file, set).apply()
        }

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
