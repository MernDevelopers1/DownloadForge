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
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

/** Engine statuses of a run that is still moving bytes. */
private val RUNNING = setOf("queued", "probing", "downloading", "assembling")

enum class FilterTab {
    ALL, DOWNLOADING, COMPLETED
}

class DownloadViewModel(application: Application) : AndroidViewModel(application), AndroidDownloadListener {

    private val engine = DownloadForgeApplication.instance.engine

    private val _downloads = MutableStateFlow<List<AndroidJobSummary>>(emptyList())
    val downloads: StateFlow<List<AndroidJobSummary>> = _downloads.asStateFlow()

    private val _activeProgress = MutableStateFlow<Map<String, AndroidJobProgress>>(emptyMap())
    val activeProgress: StateFlow<Map<String, AndroidJobProgress>> = _activeProgress.asStateFlow()

    private val _selectedTab = MutableStateFlow(FilterTab.ALL)
    val selectedTab: StateFlow<FilterTab> = _selectedTab.asStateFlow()

    private val _globalSpeedLimitKbps = MutableStateFlow(0L)
    val globalSpeedLimitKbps: StateFlow<Long> = _globalSpeedLimitKbps.asStateFlow()

    private val _downloadDirectory = MutableStateFlow(
        DownloadStorageManager.getDownloadDirectory(application).absolutePath
    )
    val downloadDirectory: StateFlow<String> = _downloadDirectory.asStateFlow()

    private val _defaultConnections = MutableStateFlow(
        DownloadStorageManager.getDefaultConnections(application)
    )
    val defaultConnections: StateFlow<Int> = _defaultConnections.asStateFlow()

    private val _scheduleDelayMinutes = MutableStateFlow(
        DownloadStorageManager.getScheduleDelayMinutes(application)
    )
    val scheduleDelayMinutes: StateFlow<Int> = _scheduleDelayMinutes.asStateFlow()

    private val _isUpdatingExtractor = MutableStateFlow(false)
    val isUpdatingExtractor: StateFlow<Boolean> = _isUpdatingExtractor.asStateFlow()

    private val _errorMessage = MutableStateFlow<String?>(null)
    val errorMessage: StateFlow<String?> = _errorMessage.asStateFlow()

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
        val onOverwrite: () -> Unit,
        val onRename: () -> Unit
    )
    private val _duplicatePrompt = MutableStateFlow<DuplicatePromptState?>(null)
    val duplicatePrompt: StateFlow<DuplicatePromptState?> = _duplicatePrompt.asStateFlow()

    fun clearDuplicatePrompt() {
        _duplicatePrompt.value = null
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

    init {
        refresh()
    }

    override fun onCleared() {
        engine.removeListener(listenerId)
        super.onCleared()
    }

    fun setTab(tab: FilterTab) {
        _selectedTab.value = tab
    }

    fun clearError() {
        _errorMessage.value = null
    }

    fun clearInfo() {
        _infoMessage.value = null
    }

    fun refresh() {
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val list = engine.listDownloads().toMutableList()
                val ytdlpPaths = com.downloadforge.app.service.YtDlpDownloadWorker.history(getApplication())
                for (path in ytdlpPaths) {
                    val file = java.io.File(path)
                    if (file.exists()) {
                        val already = list.any { it.filename == file.name || it.finalPath == file.absolutePath }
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
                                    category = "Video",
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
                _downloads.value = list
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

    fun setScheduleDelayMinutes(minutes: Int) {
        DownloadStorageManager.setScheduleDelayMinutes(getApplication(), minutes)
        _scheduleDelayMinutes.value = minutes
    }

    fun scheduleDownloads(delaySeconds: Long) {
        DownloadScheduleWorker.schedule(getApplication(), delaySeconds)
        val mins = delaySeconds / 60
        _infoMessage.value = if (mins > 0) "Downloads scheduled in $mins minute(s)" else "Downloads scheduled in $delaySeconds seconds"
    }

    fun cancelSchedule() {
        DownloadScheduleWorker.cancelSchedule(getApplication())
        _infoMessage.value = "Scheduled downloads cancelled"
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

    fun addDownload(
        url: String,
        filename: String?,
        connections: Int,
        isPublicOnly: Boolean,
        startImmediately: Boolean
    ) {
        val destDir = DownloadStorageManager.getDownloadDirectory(getApplication()).absolutePath
        viewModelScope.launch(Dispatchers.IO) {
            _lookingUp.value = url
            try {
                val outcome = com.downloadforge.app.extractor.DownloadRouter.route(
                    getApplication(), url, filename?.ifBlank { null }, destDir, connections.toUInt(), isPublicOnly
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
                    _duplicatePrompt.value = DuplicatePromptState(outcome.title, outcome.existingFiles, outcome.onOverwrite, outcome.onRename)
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
        val typeDir = java.io.File(baseDir, if (qualityRule.startsWith("audio", ignoreCase = true) || qualityRule.equals("mp3", true) || qualityRule.equals("m4a", true)) "Music" else "Video")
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
            if (outcome is com.downloadforge.app.extractor.DownloadRouter.Outcome.Failed) _errorMessage.value = outcome.message
            else _infoMessage.value = outcome.message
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
                    DownloadStorageManager.deletePublicDownload(getApplication(), file)
                }
                com.downloadforge.app.service.YtDlpDownloadWorker.removeHistory(getApplication(), path)
                refresh()
                return
            }
            val job = _downloads.value.find { it.id == jobId }
            if (deleteFile && job != null) {
                DownloadStorageManager.deletePublicDownload(getApplication(), job.filename)
            }
            engine.removeDownload(jobId, deleteFile)
            val current = _activeProgress.value.toMutableMap()
            current.remove(jobId)
            _activeProgress.value = current
            refresh()
        } catch (e: Exception) {
            _errorMessage.value = e.message ?: "Failed to remove download"
        }
    }

    fun setSpeedLimit(kbps: Long) {
        _globalSpeedLimitKbps.value = kbps
        engine.setGlobalSpeedLimit(kbps.toULong())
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
        _errorMessage.value = "Download error [$errorCode]: $errorMessage"
        refresh()
    }
}
