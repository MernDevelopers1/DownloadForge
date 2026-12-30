package com.downloadforge.app.service

import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.storage.DownloadStorageManager
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Fallback when a site's CDN refuses DownloadForge's engine (TikTok 403s) or binds the stream to
 * yt-dlp's own session: yt-dlp downloads the file itself (the approach Seal and YTDLnis use),
 * into the same Downloads/DownloadForge folder, with progress in a notification.
 */
class YtDlpDownloadWorker(private val appContext: Context, params: WorkerParameters) :
    CoroutineWorker(appContext, params) {

    /**
     * Takes a parallel-download slot first (user request 2026-11-27): with every slot in use the
     * run goes back to WorkManager and tries again 10 s later, so a waiting video holds no
     * notification and no worker; the list shows it as queued from its tags.
     */
    override suspend fun doWork(): Result {
        val url = inputData.getString(KEY_URL) ?: return Result.failure()
        val engine = DownloadForgeApplication.instance.engine
        val slot = id.toString()
        if (!engine.acquireExternalSlot(slot)) return Result.retry()
        return try {
            // Its share of the speed limit, fixed for this run (user report 2026-11-27: videos
            // ignored the limit). 0 = no limit.
            val limit = engine.externalSpeedLimit(slot).toLong()
            val hash = inputData.getString(KEY_BT_HASH)
            if (hash != null) downloadMagnet(hash, limit) else download(url, limit)
        } finally {
            engine.releaseExternalSlot(slot)
        }
    }

    // Share WorkManager slots, notification and history with external media transfers.
    // Only the explicit Add dialog can set KEY_BT_HASH. Shared intents cannot start P2P.
    private suspend fun downloadMagnet(hash: String, limitKbps: Long): Result = withContext(Dispatchers.IO) {
        val notifyId = NOTIFICATION_BASE + (id.hashCode() and 0xFFF)
        val manager = appContext.getSystemService(NotificationManager::class.java)
        val title = "Torrent " + hash.take(12)
        val source = "magnet:?xt=urn:btih:$hash"
        setForeground(foregroundInfo(notifyId, "Finding peers", 0))
        try {
            val root = DownloadStorageManager.getDownloadDirectory(appContext).canonicalFile
            val parent = File(root, "Torrents")
            check(parent.canonicalFile.parentFile == root)
            check(parent.isDirectory || parent.mkdirs())
            // Each attempt owns a fresh folder, never overwrite unrelated user files.
            val folder = File(parent, "BT-${hash.take(12)}-${java.util.UUID.randomUUID()}")
            check(folder.mkdir())
            val transfer = DownloadForgeApplication.instance.engine.startPublicMagnet(
                hash, folder.absolutePath, limitKbps.toULong()
            )
            try {
                var previous = 0L
                while (true) {
                    val status = transfer.progress()
                    if (status.finished) {
                        check(!status.failed)
                        break
                    }
                    val total = status.total.toLong()
                    val bytes = status.downloaded.toLong()
                    val pct = if (total > 0) (100.0 * bytes / total).toInt().coerceIn(0, 99) else 0
                    setProgress(workDataOf(KEY_URL to source, KEY_TITLE to title, KEY_PERCENT to pct,
                        KEY_TOTAL to total, KEY_SPEED to (bytes - previous).coerceAtLeast(0)))
                    previous = bytes
                    manager.notify(notifyId, notification(if (total > 0) "$title $pct%" else "Finding peers", pct))
                    kotlinx.coroutines.delay(1000)
                }
            } finally {
                transfer.cancel()
                transfer.close()
            }
            val files = folder.walkTopDown().onEnter { it.canonicalFile == it.absoluteFile }
                .filter { it.isFile && it.canonicalFile == it.absoluteFile }.toList()
            check(files.isNotEmpty())
            for (file in files) {
                recordHistory(appContext, file.absolutePath)
                DownloadStorageManager.registerCompletedFile(appContext, file)
            }
            FinishedNotifier.complete(appContext, id.toString(), files.first().absolutePath)
            Result.success(workDataOf(KEY_PATH to files.first().absolutePath))
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (_: Exception) {
            done(manager, notifyId, "Torrent failed", "Check the public magnet link and available storage")
            Result.failure(workDataOf(KEY_ERROR to "Torrent download failed"))
        }
    }

    private suspend fun download(url: String, limitKbps: Long): Result {
        val notifyId = NOTIFICATION_BASE + (id.hashCode() and 0xFFF)
        setForeground(foregroundInfo(notifyId, "Downloading with yt-dlp…", 0))
        // The list shows this run as a row (user report 2026-11-25): WorkManager hands the screen
        // only progress data, not the input, so the link and title travel with the percentage.
        val title = inputData.getString(KEY_TITLE) ?: inputData.getString(KEY_NAME)
        // The speed travels too, so the row and the total-speed card move (user report 2026-11-27).
        fun publish(pct: Int, speed: Long = 0L, total: Long = 0L) = setProgressAsync(
            workDataOf(KEY_URL to url, KEY_TITLE to title, KEY_PERCENT to pct, KEY_SPEED to speed, KEY_TOTAL to total)
        )
        publish(0)
        // A playlist entry names its file ("001 - Title") and folder; other downloads use the default.
        val dir = inputData.getString(KEY_DIR)?.let { File(it).apply { mkdirs() } }
            ?: File(com.downloadforge.app.extractor.FileCategories.typeDir(DownloadStorageManager.getDownloadDirectory(appContext).path, "Video")).apply { mkdirs() }
        val fixedName = inputData.getString(KEY_NAME)?.replace(Regex("[\\/:*?\"<>|%]"), "_")?.ifBlank { null }
        val processId = id.toString()
        val request = YoutubeDLRequest(url).apply {
            addOption("--no-playlist")
            // Keep the user-selected height when joining separate video and audio tracks.
            val h = inputData.getInt(KEY_HEIGHT, 0).takeIf { it > 0 }
            addOption("-f", inputData.getString(KEY_FORMAT) ?: com.downloadforge.app.extractor.RoutingRules.preferredFormat(h))
            addOption("--merge-output-format", "mp4")
            // "Title [720p].mp4" like the engine's files when the user picked a quality; else the video id.
            val tag = inputData.getString(KEY_LABEL)?.filter { it.isLetterOrDigit() || it == ' ' }?.ifBlank { null } ?: "%(id)s"
            addOption("-o", File(dir, if (fixedName != null) "$fixedName.%(ext)s" else "%(title).80B [$tag].%(ext)s").absolutePath)
            addOption("--no-mtime")
            addOption("--newline")
            addOption("--print", "after_move:filepath")
            addOption("--no-simulate")
            addOption("--progress")
            if (limitKbps > 0) addOption("--limit-rate", "${limitKbps}K")
            MediaExtractor.cookiesOption(this)
        }
        val nm = appContext.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        var lastPct = -1
        var lastPublish = 0L
        var lastTotal = 0L
        return try {
            // Debug builds only: a marker file forces TikTok's 403 so the reviewer can exercise
            // the WebView fallback on a device (P12F-5 acceptance: "with the 403 forced first").
            if ((appContext.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0 &&
                File(appContext.filesDir, "force_tiktok_403").exists() &&
                com.downloadforge.app.extractor.TikTokMedia.isTikTokUrl(url)
            ) throw IllegalStateException("ERROR: [TikTok] HTTP Error 403: Forbidden (forced for testing)")
            val path = if (inputData.getBoolean(KEY_EXTRACT_AUDIO, false)) {
                withContext(Dispatchers.IO) {
                    val source = AudioTrackExport.resolve(appContext, processId, url)
                    AudioTrackExport.save(appContext, source, dir, fixedName ?: title ?: "Audio", limitKbps) { pct, total ->
                        if (pct != lastPct) {
                            lastPct = pct
                            publish(pct, 0L, total)
                            nm.notify(notifyId, notification("Saving audio $pct%", pct))
                        }
                    }.absolutePath
                }
            } else {
                val response = withContext(Dispatchers.IO) {
                    YoutubeDL.getInstance().execute(request, processId) { progress, eta, line ->
                        val pct = progress.toInt().coerceIn(0, 100)
                        val speed = com.downloadforge.app.ui.model.YtDlpRuns.speedOf(line) ?: 0L
                        // The size of the stream being downloaded (video, then audio), for "40 / 100 MB".
                        com.downloadforge.app.ui.model.YtDlpRuns.sizeOf(line)?.let { lastTotal = it }
                        // Every new percent, and once a second between them so a slow video's speed still moves.
                        val now = android.os.SystemClock.elapsedRealtime()
                        if (pct != lastPct || now - lastPublish >= PUBLISH_EVERY_MS) {
                            lastPct = pct
                            lastPublish = now
                            publish(pct, speed, lastTotal)
                            val rate = if (speed > 0) " · " + com.downloadforge.app.ui.model.Units.speed(speed) else ""
                            nm.notify(notifyId, notification("Downloading with yt-dlp… ${pct}%$rate (${eta}s left)", pct))
                        }
                    }
                }
                response.out.lines().map { it.trim() }.lastOrNull { it.startsWith("/") && File(it).exists() }
            }
            if (path == null) {
                recordFailure(appContext, processId, url, inputData.getString(KEY_TITLE) ?: inputData.getString(KEY_LABEL), "yt-dlp finished without a file")
                done(nm, notifyId, "Download failed", "yt-dlp finished without a file")
                return Result.failure()
            }
            DownloadStorageManager.registerCompletedFile(appContext, File(path))
            recordHistory(appContext, path)
            // "Download complete" with Open | Share, like the engine's downloads.
            FinishedNotifier.complete(appContext, processId, path)
            Result.success(workDataOf(KEY_PATH to path))
        } catch (e: Exception) {
            if (isStopped) YoutubeDL.getInstance().destroyProcessById(processId)
            // F-5 (2026-11-14): TikTok refused yt-dlp's download. Read the post in the in-app WebView
            // and let the engine download the same quality with the browser's cookies.
            if (!inputData.getBoolean(KEY_EXTRACT_AUDIO, false) && com.downloadforge.app.extractor.TikTokMedia.fallbackApplies(url, e.message)) {
                val handedOver = tikTokWebViewFallback(url, dir.absolutePath, fixedName)
                if (handedOver != null) {
                    done(nm, notifyId, "Continued in the in-app browser", handedOver)
                    return Result.success()
                }
            }
            if (e is kotlinx.coroutines.CancellationException) throw e
            val msg = if (inputData.getBoolean(KEY_EXTRACT_AUDIO, false)) "Could not save the audio track" else MediaExtractor.friendlyErrorFor(e.message)
            android.util.Log.e("YtDlpWorker", "Media download failed (${e.javaClass.simpleName})")
            recordFailure(appContext, processId, url, inputData.getString(KEY_TITLE) ?: inputData.getString(KEY_LABEL), msg)
            done(nm, notifyId, "Download failed", msg)
            Result.failure(workDataOf(KEY_ERROR to msg))
        }
    }

    /** The engine job's file name, or null when the WebView did not offer the chosen quality. */
    private suspend fun tikTokWebViewFallback(url: String, directory: String, fixedName: String?): String? {
        val label = inputData.getString(KEY_LABEL)
        val probe = com.downloadforge.app.extractor.TikTokMedia.probeWithWebView(appContext, url) ?: return null
        val option = com.downloadforge.app.extractor.TikTokMedia.sameQuality(probe.options, label) ?: return null
        val direct = option.direct ?: return null
        val name = fixedName?.let { "$it.mp4" } ?: com.downloadforge.app.extractor.QualityOptions.fileName(probe.title, option)
        android.util.Log.i("YtDlpWorker", "TikTok refused yt-dlp; WebView fallback at ${option.label}")
        // Shared links are public-only (A5.15).
        val id = com.downloadforge.app.DownloadForgeApplication.instance.engine.addDownloadWithHeaders(
            direct.url, name, directory, 4u, true, direct.headersJson
        )
        DownloadForegroundService.start(appContext, id)
        return name
    }

    private fun done(nm: NotificationManager, notifyId: Int, title: String, text: String) {
        nm.notify(notifyId + 1, NotificationCompat.Builder(appContext, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle(title).setContentText(text).setAutoCancel(true).build())
    }

    private fun notification(text: String, pct: Int) =
        NotificationCompat.Builder(appContext, DownloadForgeApplication.CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("DownloadForge")
            .setContentText(text)
            .setProgress(100, pct, pct == 0)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()

    private fun foregroundInfo(notifyId: Int, text: String, pct: Int): ForegroundInfo =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(notifyId, notification(text, pct), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(notifyId, notification(text, pct))
        }

    companion object {
        const val KEY_URL = "url"
        private const val KEY_BT_HASH = "public_magnet_hash"

        fun enqueueMagnet(context: Context, hash: String) {
            require(Regex("[a-f0-9]{40}").matches(hash))
            val source = "magnet:?xt=urn:btih:$hash"
            val title = "Torrent " + hash.take(12)
            val request = OneTimeWorkRequestBuilder<YtDlpDownloadWorker>()
                .setInputData(workDataOf(KEY_URL to source, KEY_BT_HASH to hash, KEY_TITLE to title))
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .setBackoffCriteria(androidx.work.BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS)
                .addTag(TAG).addTag(TAG_URL + source).addTag(TAG_TITLE + title).build()
            WorkManager.getInstance(context).enqueueUniqueWork("bt:$hash", ExistingWorkPolicy.KEEP, request)
        }

        private const val KEY_EXTRACT_AUDIO = "extract_audio"
        const val KEY_HEIGHT = "height"
        const val KEY_FORMAT = "format"
        const val KEY_LABEL = "label"
        const val KEY_DIR = "dir"
        const val KEY_NAME = "name"
        const val KEY_PATH = "path"
        const val KEY_ERROR = "error"
        const val KEY_TITLE = "title"
        const val KEY_PERCENT = "percent"
        const val KEY_SPEED = "speed"
        const val KEY_TOTAL = "total"
        private const val TAG_URL = "ytdlp-url:"
        private const val TAG_TITLE = "ytdlp-title:"
        private const val PUBLISH_EVERY_MS = 1000L
        const val TAG = "downloadforge_ytdlp"
        private const val NOTIFICATION_BASE = 12000
        private const val HISTORY = "ytdlp_history"
        private const val FAILED_HISTORY = "ytdlp_failed_history"

        data class FailedJob(val id: String, val url: String, val filename: String, val error: String)

        fun recordFailure(context: Context, id: String, url: String, label: String?, error: String) {
            val prefs = context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE)
            val list = (prefs.getString(FAILED_HISTORY, "") ?: "").split('\n').filter { it.isNotBlank() }.toMutableList()
            val filename = label?.ifBlank { null } ?: url.substringAfterLast('/').substringBefore('?').ifBlank { "video" }
            val item = "$id\t$url\t$filename\t$error"
            list.removeAll { it.startsWith("$id\t") }
            list.add(0, item)
            prefs.edit().putString(FAILED_HISTORY, list.take(100).joinToString("\n")).apply()
        }

        fun failedHistory(context: Context): List<FailedJob> {
            val prefs = context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE)
            return (prefs.getString(FAILED_HISTORY, "") ?: "")
                .split('\n')
                .filter { it.isNotBlank() }
                .mapNotNull { line ->
                    val parts = line.split('\t')
                    if (parts.size >= 4) FailedJob(parts[0], parts[1], parts[2], parts[3]) else null
                }
        }

        fun removeFailed(context: Context, id: String) {
            val prefs = context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE)
            val list = (prefs.getString(FAILED_HISTORY, "") ?: "")
                .split('\n')
                .filter { it.isNotBlank() && !it.startsWith("$id\t") }
                .toMutableList()
            prefs.edit().putString(FAILED_HISTORY, list.joinToString("\n")).apply()
        }

        /**
         * The list row of a yt-dlp run that has not finished: running with its progress, or
         * waiting (enqueued, retrying for a slot) with the link and title from its tags.
         */
        fun runOf(info: androidx.work.WorkInfo): com.downloadforge.app.ui.model.YtDlpRun? {
            val p = info.progress
            val url = p.getString(KEY_URL) ?: info.tags.firstOrNull { it.startsWith(TAG_URL) }?.removePrefix(TAG_URL) ?: return null
            val title = p.getString(KEY_TITLE) ?: info.tags.firstOrNull { it.startsWith(TAG_TITLE) }?.removePrefix(TAG_TITLE)
            return com.downloadforge.app.ui.model.YtDlpRun(
                info.id.toString(), url, title, p.getInt(KEY_PERCENT, 0),
                speedBytes = p.getLong(KEY_SPEED, 0L),
                waiting = info.state != androidx.work.WorkInfo.State.RUNNING,
                totalBytes = p.getLong(KEY_TOTAL, 0L),
            )
        }

        fun enqueue(
            context: Context, url: String, height: Int? = null, format: String? = null, label: String? = null,
            directory: String? = null, name: String? = null, title: String? = null,
            audioSource: com.downloadforge.app.extractor.QualityOptions.Format? = null,
        ) {
            val extractAudio = audioSource != null
            val data = workDataOf(
                KEY_URL to url,
                KEY_HEIGHT to (height ?: 0),
                KEY_EXTRACT_AUDIO to extractAudio,
                KEY_FORMAT to format,
                KEY_LABEL to label,
                KEY_DIR to directory,
                KEY_NAME to name,
                KEY_TITLE to title
            )
            val request = OneTimeWorkRequestBuilder<YtDlpDownloadWorker>()
                .setInputData(data)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                // A run waiting for a parallel-download slot asks again every 10 s.
                .setBackoffCriteria(androidx.work.BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS)
                .addTag(TAG)
                // WorkManager shows a waiting run's tags but not its input: the list reads them.
                .addTag(TAG_URL + url)
                .apply { title?.ifBlank { null }?.let { addTag(TAG_TITLE + it) } }
                .build()
            if (audioSource != null) AudioTrackExport.remember(request.id.toString(), audioSource)
            // One run per link and quality: sharing the same link twice does not download it twice,
            // but the same video in another quality is a separate download.
            WorkManager.getInstance(context)
                .enqueueUniqueWork("ytdlp:${if (extractAudio) "audio" else height ?: 0}:${format.orEmpty()}:$url", ExistingWorkPolicy.KEEP, request)
        }

        @Synchronized
        private fun recordHistory(context: Context, path: String) {
            if ('\n' in path || '\r' in path) return
            DownloadStorageManager.remember(context, "ytdlp:$path", File(path))
            val prefs = context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE)
            val list = (prefs.getString(HISTORY, "") ?: "").split('\n').filter { it.isNotBlank() }.toMutableList()
            list.remove(path); list.add(0, path)
            list.drop(200).forEach { DownloadStorageManager.forget(context, "ytdlp:$it") }
            prefs.edit().putString(HISTORY, list.take(200).joinToString("\n")).apply()
        }

        fun history(context: Context): List<String> =
            (context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE).getString(HISTORY, "") ?: "")
                .split('\n').filter { it.isNotBlank() && File(it).exists() }

        @Synchronized
        fun removeHistory(context: Context, path: String) {
            DownloadStorageManager.forget(context, "ytdlp:$path")
            val prefs = context.getSharedPreferences("downloadforge_prefs", Context.MODE_PRIVATE)
            val list = (prefs.getString(HISTORY, "") ?: "")
                .split('\n')
                .filter { it.isNotBlank() && it != path }
                .toMutableList()
            prefs.edit().putString(HISTORY, list.joinToString("\n")).apply()
        }
    }
}

/** Keeps the bundled yt-dlp current: sites change weekly, a stale extractor is the first failure. */
class YtDlpUpdateWorker(private val appContext: Context, params: WorkerParameters) :
    CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result {
        val r = MediaExtractor.updateExtractor(appContext)
        android.util.Log.i("YtDlpUpdate", r.message)
        return if (r.success) Result.success() else Result.retry()
    }

    companion object {
        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<YtDlpUpdateWorker>(7, TimeUnit.DAYS)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).build())
                .build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork("ytdlp_update", ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
