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
                val list = engine.listDownloads()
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
            try {
                var actualUrl = url
                var actualFilename = filename?.ifBlank { null }
                var actualHeaders: String? = null

                if (MediaExtractor.isSupportedVideoUrl(url)) {
                    val extracted = MediaExtractor.extractMedia(url, getApplication())
                    if (extracted == null) {
                        _errorMessage.value = MediaExtractor.friendlyError()
                        return@launch
                    }
                    actualUrl = extracted.streamUrl
                    actualHeaders = extracted.headersJson
                    if (actualFilename == null) {
                        actualFilename = extracted.title
                    }
                }

                val jobId = engine.addDownloadWithHeaders(
                    url = actualUrl,
                    filename = actualFilename,
                    directory = destDir,
                    connections = connections.toUInt(),
                    isPublicOnly = isPublicOnly,
                    headersJson = actualHeaders
                )
                refresh()
                if (startImmediately) {
                    startDownload(jobId)
                }
            } catch (e: Exception) {
                _errorMessage.value = e.message ?: "Failed to add download"
            }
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
