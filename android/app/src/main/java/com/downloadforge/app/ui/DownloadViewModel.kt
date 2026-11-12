package com.downloadforge.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.service.DownloadForegroundService
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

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

    init {
        engine.setListener(this)
        refresh()
    }

    fun setTab(tab: FilterTab) {
        _selectedTab.value = tab
    }

    fun clearError() {
        _errorMessage.value = null
    }

    fun refresh() {
        viewModelScope.launch {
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
    ): Result<String> {
        val destDir = getApplication<Application>().filesDir.resolve("downloads").apply { mkdirs() }.absolutePath
        return try {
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
            Result.success(jobId)
        } catch (e: Exception) {
            _errorMessage.value = e.message ?: "Failed to add download"
            Result.failure(e)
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
        current[progress.jobId] = progress
        _activeProgress.value = current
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
