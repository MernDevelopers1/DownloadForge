package com.downloadforge.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.service.DownloadForegroundService
import com.downloadforge.app.service.DownloadScheduleWorker
import com.downloadforge.app.storage.DownloadStorageManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import com.downloadforge.app.ui.model.Tab
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

/** Engine statuses of a run that is still moving bytes. */
private val RUNNING = setOf("queued", "probing", "downloading", "assembling")


class DownloadViewModel(application: Application) : AndroidViewModel(application), AndroidDownloadListener {

    private val engine = DownloadForgeApplication.instance.engine

    private val _downloads = MutableStateFlow<List<AndroidJobSummary>>(emptyList())
    val downloads: StateFlow<List<AndroidJobSummary>> = _downloads.asStateFlow()

    private val _activeProgress = MutableStateFlow<Map<String, AndroidJobProgress>>(emptyMap())
    val activeProgress: StateFlow<Map<String, AndroidJobProgress>> = _activeProgress.asStateFlow()

    /** Phase 13 settings (appearance, notifications, schedule): one store for the whole app. */
    val settings = com.downloadforge.app.storage.AppSettings.get(application)

    private val _selectedTab = MutableStateFlow(Tab.ALL)
    val selectedTab: StateFlow<Tab> = _selectedTab.asStateFlow()

    private val _query = MutableStateFlow("")
    val query: StateFlow<String> = _query.asStateFlow()

    private val _searching = MutableStateFlow(false)
    val searching: StateFlow<Boolean> = _searching.asStateFlow()

    private val _downloadDirectory = MutableStateFlow(
        DownloadStorageManager.getDownloadDirectory(application).absolutePath
    )
    val downloadDirectory: StateFlow<String> = _downloadDirectory.asStateFlow()

    private val _defaultConnections = MutableStateFlow(
        DownloadStorageManager.getDefaultConnections(application)
    )
    val defaultConnections: StateFlow<Int> = _defaultConnections.asStateFlow()

    private val _isUpdatingExtractor = MutableStateFlow(false)
    val isUpdatingExtractor: StateFlow<Boolean> = _isUpdatingExtractor.asStateFlow()

    private val _errorMessage = MutableStateFlow<String?>(null)
    val errorMessage: StateFlow<String?> = _errorMessage.asStateFlow()
    private val _browserFallback = MutableStateFlow<String?>(null)
    val browserFallback = _browserFallback.asStateFlow()

    private val _infoMessage = MutableStateFlow<String?>(null)
    val infoMessage: StateFlow<String?> = _infoMessage.asStateFlow()

    /** A link whose qualities are on screen; the app never picks one itself. */
    data class QualityPrompt(
        val probe: com.downloadforge.app.extractor.Probe,
        val filename: String?,
        val connections: Int,
        val isPublicOnly: Boolean,
        val startImmediately: Boolean,
    )
    private val _qualityPrompt = MutableStateFlow<QualityPrompt?>(null)
    val qualityPrompt: StateFlow<QualityPrompt?> = _qualityPrompt.asStateFlow()

    data class DuplicatePromptState(
        val title: String,
        val existingFiles: List<String>,
        val prepare: (Boolean) -> com.downloadforge.app.extractor.DownloadRouter.Outcome.EngineJob,
        val startImmediately: Boolean
    )
    private val _duplicatePrompt = MutableStateFlow<DuplicatePromptState?>(null)
    val duplicatePrompt: StateFlow<DuplicatePromptState?> = _duplicatePrompt.asStateFlow()

    fun clearDuplicatePrompt() {
        _duplicatePrompt.value = null
    }

    fun confirmDuplicate(overwrite: Boolean) {
        val prompt = _duplicatePrompt.value ?: return
        if (!_duplicatePrompt.compareAndSet(prompt, null)) return
        viewModelScope.launch(Dispatchers.IO) {
            try {
                handleOutcome(prompt.prepare(overwrite), prompt.startImmediately)
            } catch (e: Exception) {
                _errorMessage.value = e.message ?: "Failed to prepare downloads"
                refresh()
            }
        }
    }

    data class PlaylistPrompt(
        val playlist: com.downloadforge.app.extractor.PlaylistOptions.Playlist,
        val connections: Int,
        val isPublicOnly: Boolean,
        val startImmediately: Boolean,
    )
    /** A `v=…&list=…` link: the user picks "This video" or "The whole playlist" first. */
    data class VideoOrPlaylist(val url: String, val filename: String?, val playlist: PlaylistPrompt)
    private val _videoOrPlaylist = MutableStateFlow<VideoOrPlaylist?>(null)
    val videoOrPlaylist: StateFlow<VideoOrPlaylist?> = _videoOrPlaylist.asStateFlow()

    fun chooseThisVideo(choice: VideoOrPlaylist) {
        _videoOrPlaylist.value = null
        addDownload(
            com.downloadforge.app.extractor.PlaylistOptions.withoutPlaylist(choice.url), choice.filename,
            choice.playlist.connections, choice.playlist.isPublicOnly, choice.playlist.startImmediately
        )
    }

    fun chooseWholePlaylist(choice: VideoOrPlaylist) {
        _videoOrPlaylist.value = null
        _playlistPrompt.value = choice.playlist
    }

    fun dismissVideoOrPlaylist() {
        _videoOrPlaylist.value = null
    }

    private val _playlistPrompt = MutableStateFlow<PlaylistPrompt?>(null)
    val playlistPrompt: StateFlow<PlaylistPrompt?> = _playlistPrompt.asStateFlow()

    /** The link being looked up (spinner), or null. */
    private val _lookingUp = MutableStateFlow<String?>(null)
    val lookingUp: StateFlow<String?> = _lookingUp.asStateFlow()

    // One of several listeners: the foreground service listens too (Phase 10 review).
    private val listenerId: ULong = engine.addListener(this)

    /** Running yt-dlp downloads (video sites): rows of their own, they have no engine job. */
    private val _ytdlpRuns = MutableStateFlow<List<AndroidJobSummary>>(emptyList())
    val ytdlpRuns: StateFlow<List<AndroidJobSummary>> = _ytdlpRuns.asStateFlow()

    /** Playlist entries not handed over yet: the whole playlist shows at once. */
    private val _playlistPending = MutableStateFlow<List<AndroidJobSummary>>(emptyList())
    val playlistPending: StateFlow<List<AndroidJobSummary>> = _playlistPending.asStateFlow()

    /** Their live progress (percent, yt-dlp's speed, waiting for a slot), keyed like the rows. */
    private val _ytdlpProgress = MutableStateFlow<Map<String, AndroidJobProgress>>(emptyMap())
    val ytdlpProgress: StateFlow<Map<String, AndroidJobProgress>> = _ytdlpProgress.asStateFlow()

    init {
        refresh()
        // User report 2026-11-25: a finished yt-dlp download did not show until something else
        // refreshed the list. Follow WorkManager: show the runs, reload the list when one ends.
        viewModelScope.launch {
            var finished = emptySet<java.util.UUID>()
            androidx.work.WorkManager.getInstance(getApplication())
                .getWorkInfosByTagFlow(com.downloadforge.app.service.YtDlpDownloadWorker.TAG)
                .collect { infos ->
                    val runs = infos.filter { !it.state.isFinished }.mapNotNull { info ->
                        com.downloadforge.app.service.YtDlpDownloadWorker.runOf(info)
                    }
                    _ytdlpRuns.value = com.downloadforge.app.ui.model.YtDlpRuns.summaries(runs)
                    _ytdlpProgress.value = com.downloadforge.app.ui.model.YtDlpRuns.progress(runs)
                    val ended = infos.filter { it.state.isFinished }.map { it.id }.toSet()
                    if (!finished.containsAll(ended)) refresh()
                    finished = ended
                }
        }
        // A playlist batch adds its entries one by one in the background: reload as it goes, and
        // show the entries not handed over yet as pending rows (user request 2026-11-27).
        viewModelScope.launch {
            androidx.work.WorkManager.getInstance(getApplication())
                .getWorkInfosByTagFlow(com.downloadforge.app.service.PlaylistBatchWorker.TAG)
                .collect {
                    refresh()
                    _playlistPending.value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                        com.downloadforge.app.service.PlaylistBatchWorker.pending(getApplication())
                    }
                }
        }
    }

    /**
     * The app came to the front: reload the list. Jobs added while it was away (a playlist batch,
     * the TikTok fallback, a queued add) send no engine event until they start (phone run 2026-11-25).
     */
    fun onScreenShown() = refresh()

    /** Takes a pending playlist entry off the batch; it is skipped when its turn comes. */
    private fun cancelPending(id: String) {
        val (file, index) = com.downloadforge.app.ui.model.PlaylistPending.parse(id) ?: return
        val app = getApplication<android.app.Application>()
        com.downloadforge.app.service.PlaylistBatchWorker.cancelEntry(app, file, index)
        _playlistPending.value = _playlistPending.value.filter { it.id != id }
    }

    /** Stops a running yt-dlp download (it cannot pause); its partial file stays out of the list. */
    private fun stopYtDlp(id: String) {
        val uuid = runCatching { java.util.UUID.fromString(id.removePrefix(com.downloadforge.app.ui.model.YtDlpRuns.PREFIX)) }.getOrNull() ?: return
        androidx.work.WorkManager.getInstance(getApplication()).cancelWorkById(uuid)
    }

    override fun onCleared() {
        engine.removeListener(listenerId)
        super.onCleared()
    }

    fun setTab(tab: Tab) {
        _selectedTab.value = tab
    }

    fun setQuery(q: String) {
        _query.value = q
    }

    fun setSearching(on: Boolean) {
        _searching.value = on
        if (!on) _query.value = ""
    }

    fun clearError() {
        _errorMessage.value = null
        _browserFallback.value = null
    }

    fun clearInfo() {
        _infoMessage.value = null
    }

    fun refresh() {
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val engineJobs = engine.listDownloads()
                val list = mutableListOf<AndroidJobSummary>()
                val ytdlpPaths = com.downloadforge.app.service.YtDlpDownloadWorker.history(getApplication())
                for (path in ytdlpPaths) {
                    val file = java.io.File(path)
                    if (file.exists()) {
                        val already = (engineJobs + list).any { com.downloadforge.app.storage.SavedFile.samePath(it.finalPath, file.absolutePath) }
                        if (!already) {
                            list.add(
                                AndroidJobSummary(
                                    id = "ytdlp:" + file.absolutePath,
                                    url = "",
                                    filename = file.name,
                                    directory = file.parent ?: "",
                                    finalPath = file.absolutePath,
                                    totalBytes = file.length().toULong(),
                                    downloadedBytes = file.length().toULong(),
                                    status = "complete",
                                    category = if (file.parentFile?.name?.startsWith("BT-") == true) "Other" else "Video",
                                    errorCode = null,
                                    errorMessage = null,
                                    isPublicOnly = false
                                )
                            )
                        }
                    }
                }
                val failedYtdlp = com.downloadforge.app.service.YtDlpDownloadWorker.failedHistory(getApplication())
                for (f in failedYtdlp) {
                    val already = list.any { it.id == "ytdlp-failed:" + f.id }
                    if (!already) {
                        list.add(
                            AndroidJobSummary(
                                id = "ytdlp-failed:" + f.id,
                                url = f.url,
                                filename = f.filename,
                                directory = "",
                                finalPath = "",
                                totalBytes = 0uL,
                                downloadedBytes = 0uL,
                                status = "error",
                                category = "Video",
                                errorCode = "YTDLP_ERROR",
                                errorMessage = f.error,
                                isPublicOnly = false
                            )
                        )
                    }
                }
                _downloads.value = com.downloadforge.app.ui.model.DownloadRows.newestFirst(engineJobs, list) { job ->
                    java.io.File(job.finalPath?.ifBlank { null } ?: java.io.File(job.directory, job.filename).path).lastModified()
                }
            } catch (e: Exception) {
                _errorMessage.value = "Failed to list downloads: ${e.message}"
            }
        }
    }

    fun setDownloadDirectory(path: String) {
        DownloadStorageManager.setDownloadDirectory(getApplication(), path)
        _downloadDirectory.value = DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
    }

    fun setDefaultConnections(connections: Int) {
        DownloadStorageManager.setDefaultConnections(getApplication(), connections)
        _defaultConnections.value = connections
    }

    /** Board "MobQueues": saving the schedule (re)plans or cancels the queue's start. */
    fun setSchedule(s: com.downloadforge.app.service.QueueSchedule) {
        settings.setSchedule(s)
        DownloadScheduleWorker.apply(getApplication(), s)
    }

    /** Pause every running download (queue card, notification and widget do the same). */
    fun pauseAll() {
        com.downloadforge.app.service.DownloadControl.pauseAll()
        _activeProgress.value = emptyMap()
        refresh()
    }

    /** Start every waiting (queued or paused) download. */
    fun startAll() {
        _downloads.value.filter { it.status == "queued" || it.status == "paused" }
            .filterNot { it.id.startsWith("ytdlp") }
            .forEach { DownloadForegroundService.start(getApplication(), it.id) }
        refresh()
    }

    /** A failed download: the engine resumes from its saved parts; a failed yt-dlp run is added again. */
    fun retry(jobId: String) {
        if (jobId.startsWith("ytdlp-failed:")) {
            val job = _downloads.value.find { it.id == jobId } ?: return
            removeDownload(jobId, deleteFile = false)
            addDownload(job.url, null, _defaultConnections.value, isPublicOnly = job.isPublicOnly, startImmediately = true)
            return
        }
        startDownload(jobId)
    }

    /** The engine's last known progress (with its connections) for a job that is not running. */
    fun snapshot(jobId: String): AndroidJobProgress? = try {
        if (jobId.startsWith("ytdlp")) null else engine.getJobProgress(jobId)
    } catch (e: Exception) {
        null
    }

    fun updateExtractor() {
        if (_isUpdatingExtractor.value) return
        _isUpdatingExtractor.value = true
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val res = MediaExtractor.updateExtractor(getApplication())
                if (res.success) {
                    _infoMessage.value = res.message
                } else {
                    _errorMessage.value = res.message
                }
            } catch (e: Exception) {
                _errorMessage.value = "Extractor update failed: ${e.message}"
            } finally {
                _isUpdatingExtractor.value = false
            }
        }
    }

    /** Browser downloads can be extensionless. Never pass their credentials to the extractor. */
    fun downloadBrowserFile(url: String, name: String, userAgent: String, cookie: String?) {
        val headers = org.json.JSONObject().put("User-Agent", userAgent)
        if (!cookie.isNullOrBlank()) headers.put("Cookie", cookie)
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val base = DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
                val dir = com.downloadforge.app.extractor.FileCategories.dirFor(base, name, url)
                val id = engine.addDownloadWithHeaders(
                    url, name, dir, defaultConnections.value.toUInt(), true, headers.toString()
                )
                startDownload(id)
                _infoMessage.value = "Added to Downloads: $name"
            } catch (_: uniffi.download_jni.DownloadForgeException.PolicyBlocked) {
                _errorMessage.value = "Only public web downloads are supported."
            } catch (_: Exception) {
                _errorMessage.value = "Could not start this file. Sign in if required and try the original link again."
            }
        }
    }

    fun addDownload(
        url: String,
        filename: String?,
        connections: Int,
        isPublicOnly: Boolean,
        startImmediately: Boolean,
        browserMedia: Boolean = false
    ) {
        val destDir = DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
        viewModelScope.launch(Dispatchers.IO) {
            _lookingUp.value = url
            try {
                val outcome = com.downloadforge.app.extractor.DownloadRouter.route(
                    getApplication(), url, filename?.ifBlank { null }, destDir, connections.toUInt(), isPublicOnly, browserMedia
                )
                if (outcome is com.downloadforge.app.extractor.DownloadRouter.Outcome.Choose) {
                    _qualityPrompt.value = QualityPrompt(outcome.probe, filename?.ifBlank { null }, connections, isPublicOnly, startImmediately)
                } else if (outcome is com.downloadforge.app.extractor.DownloadRouter.Outcome.ChoosePlaylist) {
                    val prompt = PlaylistPrompt(outcome.playlist, connections, isPublicOnly, startImmediately)
                    if (com.downloadforge.app.extractor.PlaylistOptions.isVideoInPlaylistUrl(url)) {
                        _videoOrPlaylist.value = VideoOrPlaylist(url, filename?.ifBlank { null }, prompt)
                    } else {
                        _playlistPrompt.value = prompt
                    }
                } else if (outcome is com.downloadforge.app.extractor.DownloadRouter.Outcome.DuplicatePrompt) {
                    _duplicatePrompt.value = DuplicatePromptState(outcome.title, outcome.existingFiles, outcome.prepare, startImmediately)
                } else {
                    handleOutcome(outcome, startImmediately)
                }
            } catch (e: uniffi.download_jni.DownloadForgeException.PolicyBlocked) {
                _errorMessage.value = "Blocked: shared links must point to public addresses (no loopback or private networks)"
            } catch (e: Exception) {
                _errorMessage.value = e.message ?: "Failed to add download"
            } finally {
                _lookingUp.value = null
            }
        }
    }

    fun chooseQuality(option: com.downloadforge.app.extractor.QualityOptions.Option) {
        val prompt = _qualityPrompt.value ?: return
        _qualityPrompt.value = null
        val destDir = DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val outcome = com.downloadforge.app.extractor.DownloadRouter.download(
                    getApplication(), prompt.probe, option, prompt.filename, destDir, prompt.connections.toUInt(), prompt.isPublicOnly
                )
                handleOutcome(outcome, prompt.startImmediately)
            } catch (e: Exception) {
                _errorMessage.value = e.message ?: "Failed to add download"
            }
        }
    }

    fun cancelQuality() {
        _qualityPrompt.value = null
    }

    fun dismissPlaylist() {
        _playlistPrompt.value = null
    }

    fun downloadPlaylist(
        prompt: PlaylistPrompt,
        selectedIndices: Set<Int>,
        qualityRule: String,
        numberFiles: Boolean,
        targetDir: String? = null
    ) {
        _playlistPrompt.value = null
        val baseDir = targetDir ?: DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
        // IDM-style folders: Video/<playlist>, or Music/<playlist> for an audio-only rule.
        val typeDir = java.io.File(com.downloadforge.app.extractor.FileCategories.typeDir(baseDir, if (qualityRule.startsWith("audio", ignoreCase = true) || qualityRule.equals("mp3", true) || qualityRule.equals("m4a", true)) "Music" else "Video"))
        val plDir = java.io.File(typeDir, prompt.playlist.title.replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").trim().ifBlank { "Playlist" })
        val total = prompt.playlist.entries.size
        val items = prompt.playlist.entries.mapIndexedNotNull { i, entry ->
            if (!selectedIndices.contains(i + 1)) return@mapIndexedNotNull null
            val name = if (numberFiles) {
                com.downloadforge.app.extractor.PlaylistOptions.formatPlaylistFilename(i + 1, total, entry.title)
            } else entry.title
            com.downloadforge.app.extractor.PlaylistBatch.Item(entry.url, name, entry.unavailableReason?.ifBlank { null })
        }
        // Review fix (Phase 12F): the batch runs in WorkManager with a saved cursor, so it survives
        // process death; it used to be a loop in this ViewModel's memory.
        com.downloadforge.app.service.PlaylistBatchWorker.enqueue(
            getApplication(),
            com.downloadforge.app.extractor.PlaylistBatch(
                prompt.playlist.title, plDir.absolutePath, qualityRule, prompt.connections,
                prompt.isPublicOnly, prompt.startImmediately, items
            )
        )
        _infoMessage.value = "Playlist \"${prompt.playlist.title}\": ${items.size} videos queued"
    }

    private fun handleOutcome(outcome: com.downloadforge.app.extractor.DownloadRouter.Outcome, startImmediately: Boolean) {
        val jobIds = (outcome as? com.downloadforge.app.extractor.DownloadRouter.Outcome.EngineJob)?.jobIds
        if (jobIds == null) {
            when (outcome) {
                is com.downloadforge.app.extractor.DownloadRouter.Outcome.Failed -> {
                    _browserFallback.value = outcome.browserUrl
                    _errorMessage.value = outcome.message
                }
                // No "Downloading with yt-dlp" popup (user request 2026-11-25): the run is a row in the list.
                is com.downloadforge.app.extractor.DownloadRouter.Outcome.YtDlp -> refresh()
                else -> _infoMessage.value = outcome.message
            }
            return
        }
        refresh()
        if (startImmediately) {
            jobIds.forEach { startDownload(it) }
        }
    }

    fun startDownload(jobId: String) {
        DownloadForegroundService.start(getApplication(), jobId)
        refresh()
    }

    fun pauseDownload(jobId: String) {
        if (jobId.startsWith(com.downloadforge.app.ui.model.YtDlpRuns.PREFIX)) return stopYtDlp(jobId)
        if (jobId.startsWith(com.downloadforge.app.ui.model.PlaylistPending.PREFIX)) return cancelPending(jobId)
        try {
            engine.pauseDownload(jobId)
            val current = _activeProgress.value.toMutableMap()
            current.remove(jobId)
            _activeProgress.value = current
            refresh()
        } catch (e: Exception) {
            _errorMessage.value = e.message ?: "Failed to pause download"
        }
    }

    fun removeDownload(jobId: String, deleteFile: Boolean) {
        if (jobId.startsWith(com.downloadforge.app.ui.model.YtDlpRuns.PREFIX)) return stopYtDlp(jobId)
        if (jobId.startsWith(com.downloadforge.app.ui.model.PlaylistPending.PREFIX)) return cancelPending(jobId)
        viewModelScope.launch(Dispatchers.IO) { removeSavedJob(jobId, deleteFile) }
    }

    private fun removeSavedJob(jobId: String, deleteFile: Boolean) {
        try {
            if (jobId.startsWith("ytdlp-failed:")) {
                val id = jobId.removePrefix("ytdlp-failed:")
                com.downloadforge.app.service.YtDlpDownloadWorker.removeFailed(getApplication(), id)
                refresh()
                return
            }
            if (jobId.startsWith("ytdlp:")) {
                val path = jobId.removePrefix("ytdlp:")
                val file = java.io.File(path)
                if (deleteFile) {
                    DownloadStorageManager.verifyBeforeDelete(getApplication(), jobId, file)
                    DownloadStorageManager.deletePublicDownload(getApplication(), file)
                }
                com.downloadforge.app.service.YtDlpDownloadWorker.removeHistory(getApplication(), path)
                refresh()
                return
            }
            val job = _downloads.value.find { it.id == jobId }
            // JNI owns deletion. Never reconstruct an output from today's default folder.
            val target = job?.finalPath?.takeIf { it.isNotBlank() && deleteFile }?.let { java.io.File(it) }
            if (target != null) DownloadStorageManager.verifyBeforeDelete(getApplication(), jobId, target)
            engine.removeDownload(jobId, target?.exists() == true)
            DownloadStorageManager.forget(getApplication(), jobId)
            if (deleteFile) {
                job?.finalPath?.takeIf { it.isNotBlank() }?.let { path ->
                    DownloadStorageManager.refreshDeletedPath(getApplication(), java.io.File(path))
                }
            }
            val current = _activeProgress.value.toMutableMap()
            current.remove(jobId)
            _activeProgress.value = current
            refresh()
        } catch (e: Exception) {
            _errorMessage.value = e.message ?: "Failed to remove download"
        }
    }

    fun setMaxParallel(n: Int) {
        settings.setMaxParallel(n)
        engine.setMaxParallelDownloads(settings.maxParallel.value.toUInt())
    }

    fun setSpeedLimit(kbps: Long) {
        settings.setSpeedLimitKbps(kbps)
        engine.setGlobalSpeedLimit(settings.speedLimitKbps.value.toULong())
    }

    override fun onProgress(progress: AndroidJobProgress) {
        val current = _activeProgress.value.toMutableMap()
        if (progress.status !in RUNNING) {
            if (current.remove(progress.jobId) != null) {
                _activeProgress.value = current
            }
            refresh()
            return
        }
        val first = !current.containsKey(progress.jobId)
        current[progress.jobId] = progress
        _activeProgress.value = current
        if (first) refresh()
    }

    override fun onComplete(jobId: String, finalPath: String) {
        val current = _activeProgress.value.toMutableMap()
        current.remove(jobId)
        _activeProgress.value = current
        refresh()
    }

    override fun onError(jobId: String, errorCode: String, errorMessage: String) {
        val current = _activeProgress.value.toMutableMap()
        current.remove(jobId)
        _activeProgress.value = current
        // The failed card in the list and the "Download failed" notification report it (board "MobEmpty").
        refresh()
    }
}
