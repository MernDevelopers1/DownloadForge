package com.downloadforge.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.service.DownloadForegroundService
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

    private val _errorMessage = MutableStateFlow<String?>(null)
    val errorMessage: StateFlow<String?> = _errorMessage.asStateFlow()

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

    fun addDownload(
        url: String,
        filename: String?,
        connections: Int,
        isPublicOnly: Boolean,
        startImmediately: Boolean
    ) {
        val destDir = getApplication<Application>().filesDir.resolve("downloads").apply { mkdirs() }.absolutePath
        // A public-only add resolves the host name: never on the main thread.
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val jobId = engine.addDownload(
                    url = url,
                    filename = filename?.ifBlank { null },
                    directory = destDir,
                    connections = connections.toUInt(),
                    isPublicOnly = isPublicOnly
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
        // The last events of a paused or finished run must not make it look running again
        // (the card then offered "Pause" on a paused job: Phase 10 review, on a phone).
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
        // The list's status ("queued") changes when the run starts.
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
