package com.downloadforge.app.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.platform.LocalContext
import com.downloadforge.app.storage.DownloadStorageManager
import java.io.File
import com.downloadforge.app.ui.theme.*
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary
import uniffi.download_jni.AndroidSegment

class MainActivity : ComponentActivity() {

    private val viewModel: DownloadViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android 13+: without this the foreground-service notification is silently hidden.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        // Jobs cut off when Android killed the process continue here (Phase 10 review).
        com.downloadforge.app.DownloadForgeApplication.instance.resumeInterrupted(this)
        setContent {
            DownloadForgeTheme {
                MainScreen(viewModel)
            }
        }
        // A link shared from another app: look it up here, so its quality popup is shown in the app.
        if (savedInstanceState == null) handleSharedLink(intent)
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        handleSharedLink(intent)
    }

    private fun handleSharedLink(intent: android.content.Intent?) {
        val url = intent?.getStringExtra(EXTRA_SHARED_URL) ?: return
        intent.removeExtra(EXTRA_SHARED_URL) // not again after a rotation or a return to the app
        val conns = com.downloadforge.app.storage.DownloadStorageManager.getDefaultConnections(this)
        // Shared links are public-only (A5.15).
        viewModel.addDownload(url, null, conns, isPublicOnly = true, startImmediately = true)
    }

    companion object {
        const val EXTRA_SHARED_URL = "com.downloadforge.app.SHARED_URL"
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MainScreen(viewModel: DownloadViewModel) {
    val downloads by viewModel.downloads.collectAsState()
    val activeProgress by viewModel.activeProgress.collectAsState()
    val selectedTab by viewModel.selectedTab.collectAsState()
    val speedLimit by viewModel.globalSpeedLimitKbps.collectAsState()
    val downloadDir by viewModel.downloadDirectory.collectAsState()
    val defaultConnections by viewModel.defaultConnections.collectAsState()
    val scheduleDelayMinutes by viewModel.scheduleDelayMinutes.collectAsState()
    val isUpdatingExtractor by viewModel.isUpdatingExtractor.collectAsState()
    val errorMessage by viewModel.errorMessage.collectAsState()
    val infoMessage by viewModel.infoMessage.collectAsState()
    val qualityPrompt by viewModel.qualityPrompt.collectAsState()
    val playlistPrompt by viewModel.playlistPrompt.collectAsState()
    val videoOrPlaylist by viewModel.videoOrPlaylist.collectAsState()
    val duplicatePrompt by viewModel.duplicatePrompt.collectAsState()
    val lookingUp by viewModel.lookingUp.collectAsState()
    val context = LocalContext.current

    var showAddDialog by remember { mutableStateOf(false) }
    var showSettingsDialog by remember { mutableStateOf(false) }
    var deleteCandidateJob by remember { mutableStateOf<AndroidJobSummary?>(null) }

    val filteredDownloads = remember(downloads, selectedTab) {
        when (selectedTab) {
            FilterTab.ALL -> downloads
            FilterTab.DOWNLOADING -> downloads.filter { it.status == "downloading" || it.status == "queued" }
            FilterTab.COMPLETED -> downloads.filter { it.status == "complete" }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "DOWNLOAD",
                            color = NeonCyan,
                            fontWeight = FontWeight.Black,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 20.sp
                        )
                        Text(
                            text = "FORGE",
                            color = AlertAmber,
                            fontWeight = FontWeight.Black,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 20.sp
                        )
                    }
                },
                actions = {
                    IconButton(onClick = { showSettingsDialog = true }) {
                        Icon(
                            imageVector = Icons.Default.Settings,
                            contentDescription = "Settings",
                            tint = NeonCyan
                        )
                    }
                    IconButton(onClick = { viewModel.refresh() }) {
                        Icon(
                            imageVector = Icons.Default.Refresh,
                            contentDescription = "Refresh",
                            tint = TextSecondary
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = DarkSlate
                )
            )
        },
        floatingActionButton = {
            FloatingActionButton(
                onClick = { showAddDialog = true },
                containerColor = NeonCyan,
                contentColor = DarkNavy
            ) {
                Icon(Icons.Default.Add, contentDescription = "Add Download")
            }
        },
        containerColor = DarkNavy
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
        ) {
            // Speed Limit Banner
            if (speedLimit > 0) {
                Surface(
                    color = AlertAmber.copy(alpha = 0.15f),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "Global Throttle: $speedLimit KB/s",
                        color = AlertAmber,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp)
                    )
                }
            }

            // Tab Row
            TabRow(
                selectedTabIndex = selectedTab.ordinal,
                containerColor = DarkSlate,
                contentColor = NeonCyan
            ) {
                Tab(
                    selected = selectedTab == FilterTab.ALL,
                    onClick = { viewModel.setTab(FilterTab.ALL) },
                    text = { Text("All (${downloads.size})") }
                )
                Tab(
                    selected = selectedTab == FilterTab.DOWNLOADING,
                    onClick = { viewModel.setTab(FilterTab.DOWNLOADING) },
                    text = { Text("Active") }
                )
                Tab(
                    selected = selectedTab == FilterTab.COMPLETED,
                    onClick = { viewModel.setTab(FilterTab.COMPLETED) },
                    text = { Text("Complete") }
                )
            }

            // Download List
            if (filteredDownloads.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(32.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "No downloads found",
                        color = TextSecondary,
                        fontFamily = FontFamily.Monospace
                    )
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    items(filteredDownloads, key = { it.id }) { job ->
                        DownloadItemCard(
                            job = job,
                            progress = activeProgress[job.id],
                            onStart = { viewModel.startDownload(job.id) },
                            onPause = { viewModel.pauseDownload(job.id) },
                            onOpen = { file -> DownloadStorageManager.openFile(context, file) },
                            onShare = { file -> DownloadStorageManager.shareFile(context, file) },
                            onDeleteRequest = { deleteCandidateJob = job }
                        )
                    }
                }
            }
        }

        // Add Download Dialog
        if (showAddDialog) {
            AddDownloadDialog(
                defaultConnections = defaultConnections,
                onDismiss = { showAddDialog = false },
                onAdd = { url, name, conn, startNow ->
                    viewModel.addDownload(url, name, conn, isPublicOnly = false, startImmediately = startNow)
                    showAddDialog = false
                }
            )
        }

        // Settings Dialog
        if (showSettingsDialog) {
            SettingsDialog(
                currentSpeedLimit = speedLimit,
                currentFolder = downloadDir,
                currentConnections = defaultConnections,
                currentDelayMinutes = scheduleDelayMinutes,
                isUpdatingExtractor = isUpdatingExtractor,
                onDismiss = { showSettingsDialog = false },
                onSaveThrottle = { newLimit -> viewModel.setSpeedLimit(newLimit) },
                onSaveFolder = { newFolder -> viewModel.setDownloadDirectory(newFolder) },
                onSaveConnections = { newConns -> viewModel.setDefaultConnections(newConns) },
                onScheduleDownloads = { delaySecs -> viewModel.scheduleDownloads(delaySecs) },
                onCancelSchedule = { viewModel.cancelSchedule() },
                onUpdateExtractor = { viewModel.updateExtractor() }
            )
        }

        // Delete Confirmation Dialog
        deleteCandidateJob?.let { job ->
            var deleteFileOnDisk by remember { mutableStateOf(true) }
            AlertDialog(
                onDismissRequest = { deleteCandidateJob = null },
                title = { Text("Delete Download?", color = StatusRed, fontWeight = FontWeight.Bold) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = "Are you sure you want to delete '${job.filename}'?",
                            color = TextPrimary
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(top = 8.dp)
                        ) {
                            Checkbox(
                                checked = deleteFileOnDisk,
                                onCheckedChange = { deleteFileOnDisk = it },
                                colors = CheckboxDefaults.colors(checkedColor = StatusRed)
                            )
                            Text(
                                text = "Also delete downloaded file from storage",
                                color = TextSecondary,
                                fontSize = 13.sp
                            )
                        }
                    }
                },
                confirmButton = {
                    Button(
                        onClick = {
                            viewModel.removeDownload(job.id, deleteFile = deleteFileOnDisk)
                            deleteCandidateJob = null
                        },
                        colors = ButtonDefaults.buttonColors(containerColor = StatusRed, contentColor = Color.White)
                    ) {
                        Text("Delete")
                    }
                },
                dismissButton = {
                    TextButton(onClick = { deleteCandidateJob = null }) {
                        Text("Cancel", color = TextSecondary)
                    }
                },
                containerColor = DarkSlate
            )
        }

        lookingUp?.let { url ->
            AlertDialog(
                onDismissRequest = {},
                title = { Text("Looking for qualities…", color = NeonCyan) },
                text = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        CircularProgressIndicator(color = NeonCyan, modifier = Modifier.size(24.dp), strokeWidth = 3.dp)
                        Text(url, color = TextSecondary, fontSize = 12.sp, maxLines = 2)
                    }
                },
                confirmButton = {},
                containerColor = DarkSlate
            )
        }

        qualityPrompt?.let { prompt ->
            QualityDialog(
                prompt = prompt,
                onPick = { viewModel.chooseQuality(it) },
                onDismiss = { viewModel.cancelQuality() }
            )
        }

        videoOrPlaylist?.let { choice ->
            AlertDialog(
                onDismissRequest = { viewModel.dismissVideoOrPlaylist() },
                title = { Text("Playlist link") },
                text = { Text("This link contains a video and a playlist. What do you want to download?") },
                confirmButton = {
                    TextButton(onClick = { viewModel.chooseWholePlaylist(choice) }) {
                        Text("The whole playlist (${choice.playlist.playlist.entries.size} videos)")
                    }
                },
                dismissButton = {
                    TextButton(onClick = { viewModel.chooseThisVideo(choice) }) { Text("This video") }
                }
            )
        }

        playlistPrompt?.let { prompt ->
            PlaylistDialog(
                prompt = prompt,
                onConfirm = { selected, quality, numberFiles ->
                    viewModel.downloadPlaylist(prompt, selected, quality, numberFiles)
                },
                onDismiss = { viewModel.dismissPlaylist() }
            )
        }

        duplicatePrompt?.let { prompt ->
            AlertDialog(
                onDismissRequest = { viewModel.clearDuplicatePrompt() },
                title = { Text(prompt.title, color = NeonCyan, fontWeight = FontWeight.Bold) },
                text = {
                    Text(
                        "The file \"${prompt.existingFiles.firstOrNull().orEmpty()}\" already exists. Would you like to overwrite it, or save a numbered copy?",
                        color = TextPrimary
                    )
                },
                confirmButton = {
                    TextButton(onClick = {
                        prompt.onOverwrite()
                        viewModel.clearDuplicatePrompt()
                    }) {
                        Text("Overwrite", color = AlertAmber, fontWeight = FontWeight.Bold)
                    }
                },
                dismissButton = {
                    Row {
                        TextButton(onClick = {
                            viewModel.clearDuplicatePrompt()
                        }) {
                            Text("Cancel", color = TextSecondary)
                        }
                        TextButton(onClick = {
                            prompt.onRename()
                            viewModel.clearDuplicatePrompt()
                        }) {
                            Text("Save Copy", color = NeonCyan, fontWeight = FontWeight.Bold)
                        }
                    }
                },
                containerColor = DarkSlate
            )
        }

        // Info SnackBar / Alert
        infoMessage?.let { info ->
            AlertDialog(
                onDismissRequest = { viewModel.clearInfo() },
                title = { Text("DownloadForge", color = NeonCyan) },
                text = { Text(info, color = TextPrimary) },
                confirmButton = {
                    TextButton(onClick = { viewModel.clearInfo() }) {
                        Text("OK", color = NeonCyan)
                    }
                },
                containerColor = DarkSlate
            )
        }

        // Error SnackBar / Alert
        errorMessage?.let { error ->
            AlertDialog(
                onDismissRequest = { viewModel.clearError() },
                title = { Text("DownloadForge Alert", color = AlertAmber) },
                text = { Text(error, color = TextPrimary) },
                confirmButton = {
                    TextButton(onClick = { viewModel.clearError() }) {
                        Text("OK", color = NeonCyan)
                    }
                },
                containerColor = DarkSlate
            )
        }
    }
}

@Composable
fun DownloadItemCard(
    job: AndroidJobSummary,
    progress: AndroidJobProgress?,
    onStart: () -> Unit,
    onPause: () -> Unit,
    onOpen: (File) -> Unit = {},
    onShare: (File) -> Unit = {},
    onDeleteRequest: () -> Unit
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .border(1.dp, CardBorder, RoundedCornerShape(8.dp)),
        colors = CardDefaults.cardColors(containerColor = DarkSlate),
        shape = RoundedCornerShape(8.dp)
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            // Filename & Status Badge
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = job.filename,
                    color = TextPrimary,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                    maxLines = 1,
                    modifier = Modifier.weight(1f)
                )
                Spacer(modifier = Modifier.width(8.dp))
                StatusBadge(job.status)
            }

            Spacer(modifier = Modifier.height(8.dp))

            // Progress Bar
            val percent = progress?.percent ?: when {
                job.status == "complete" -> 100.0
                job.totalBytes > 0uL -> job.downloadedBytes.toDouble() / job.totalBytes.toDouble() * 100.0
                else -> 0.0
            }
            LinearProgressIndicator(
                progress = { (percent / 100.0).toFloat() },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp)),
                color = if (job.status == "complete") StatusGreen else NeonCyan,
                trackColor = CardBorder,
            )

            // Segment Visualizer (Multi-connection graph)
            if (progress != null && progress.segments.isNotEmpty()) {
                Spacer(modifier = Modifier.height(6.dp))
                SegmentVisualizerBar(segments = progress.segments)
            }

            Spacer(modifier = Modifier.height(8.dp))

            // Speed & Size Details
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val downloadedBytes = progress?.downloadedBytes ?: job.downloadedBytes
                val totalBytes = progress?.totalBytes ?: job.totalBytes
                val speed = progress?.speedBytesPerSec ?: 0uL

                val downloadedMb = (downloadedBytes / (1024uL * 1024uL)).toLong()
                val totalMb = (totalBytes / (1024uL * 1024uL)).toLong()
                val speedKb = (speed / 1024uL).toLong()

                val sizeText = if (totalBytes > 0uL) {
                    "$downloadedMb / $totalMb MB (%.1f%%)".format(percent)
                } else {
                    "$downloadedMb MB"
                }

                Text(
                    text = sizeText,
                    color = TextSecondary,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace
                )

                if (speed > 0uL) {
                    Text(
                        text = "$speedKb KB/s",
                        color = NeonCyan,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace
                    )
                }
            }

            Spacer(modifier = Modifier.height(10.dp))

            // Actions
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End
            ) {
                if (job.status == "downloading" || progress != null) {
                    IconButton(onClick = onPause) {
                        Icon(Icons.Default.Pause, contentDescription = "Pause", tint = AlertAmber)
                    }
                } else if (job.status != "complete") {
                    IconButton(onClick = onStart) {
                        Icon(Icons.Default.PlayArrow, contentDescription = "Resume", tint = NeonCyan)
                    }
                } else {
                    val file = job.finalPath?.let { File(it) } ?: File(job.directory, job.filename)
                    if (file.exists()) {
                        IconButton(onClick = { onOpen(file) }) {
                            Icon(Icons.Default.OpenInNew, contentDescription = "Open", tint = NeonCyan)
                        }
                        IconButton(onClick = { onShare(file) }) {
                            Icon(Icons.Default.Share, contentDescription = "Share", tint = StatusGreen)
                        }
                    }
                }
                IconButton(onClick = onDeleteRequest) {
                    Icon(Icons.Default.Delete, contentDescription = "Delete", tint = StatusRed)
                }
            }
        }
    }
}

@Composable
fun SegmentVisualizerBar(segments: List<AndroidSegment>) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(4.dp)
            .clip(RoundedCornerShape(2.dp))
            .background(CardBorder)
    ) {
        for (seg in segments) {
            val weight = if (seg.end > seg.start) (seg.end - seg.start).toFloat() else 1f
            val segFraction = if (seg.end > seg.start) {
                (seg.downloaded.toFloat() / (seg.end - seg.start).toFloat()).coerceIn(0f, 1f)
            } else if (seg.done) 1f else 0f

            Box(
                modifier = Modifier
                    .weight(weight.coerceAtLeast(0.01f))
                    .fillMaxHeight()
                    .background(
                        if (seg.done) StatusGreen
                        else if (segFraction > 0f) NeonCyan.copy(alpha = 0.8f)
                        else Color.Transparent
                    )
            )
        }
    }
}

@Composable
fun StatusBadge(status: String) {
    val (bgColor, textColor) = when (status) {
        "complete" -> StatusGreen.copy(alpha = 0.2f) to StatusGreen
        "downloading" -> NeonCyan.copy(alpha = 0.2f) to NeonCyan
        "paused" -> AlertAmber.copy(alpha = 0.2f) to AlertAmber
        "error" -> StatusRed.copy(alpha = 0.2f) to StatusRed
        else -> TextSecondary.copy(alpha = 0.2f) to TextSecondary
    }

    Surface(
        color = bgColor,
        shape = RoundedCornerShape(4.dp)
    ) {
        Text(
            text = status.uppercase(),
            color = textColor,
            fontSize = 10.sp,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
        )
    }
}

@Composable
fun AddDownloadDialog(
    defaultConnections: Int,
    onDismiss: () -> Unit,
    onAdd: (url: String, filename: String?, connections: Int, startNow: Boolean) -> Unit
) {
    var url by remember { mutableStateOf("") }
    var filename by remember { mutableStateOf("") }
    var connections by remember { mutableStateOf(defaultConnections) }
    var startNow by remember { mutableStateOf(true) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Add Download", color = NeonCyan, fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = { Text("Download URL") },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = NeonCyan,
                        focusedLabelColor = NeonCyan
                    ),
                    modifier = Modifier.fillMaxWidth()
                )

                OutlinedTextField(
                    value = filename,
                    onValueChange = { filename = it },
                    label = { Text("Filename (optional)") },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = NeonCyan,
                        focusedLabelColor = NeonCyan
                    ),
                    modifier = Modifier.fillMaxWidth()
                )

                Text(
                    text = "Connections: $connections",
                    color = TextSecondary,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace
                )
                Slider(
                    value = connections.toFloat(),
                    onValueChange = { connections = it.toInt() },
                    valueRange = 1f..32f,
                    steps = 30,
                    colors = SliderDefaults.colors(
                        thumbColor = NeonCyan,
                        activeTrackColor = NeonCyan
                    )
                )

                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(
                        checked = startNow,
                        onCheckedChange = { startNow = it },
                        colors = CheckboxDefaults.colors(checkedColor = NeonCyan)
                    )
                    Text("Start immediately", color = TextPrimary, fontSize = 14.sp)
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    if (url.isNotBlank()) {
                        onAdd(url.trim(), filename.trim().ifBlank { null }, connections, startNow)
                    }
                },
                colors = ButtonDefaults.buttonColors(containerColor = NeonCyan, contentColor = DarkNavy)
            ) {
                Text("Download", fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel", color = TextSecondary)
            }
        },
        containerColor = DarkSlate
    )
}

@Composable
fun SettingsDialog(
    currentSpeedLimit: Long,
    currentFolder: String,
    currentConnections: Int,
    currentDelayMinutes: Int,
    isUpdatingExtractor: Boolean,
    onDismiss: () -> Unit,
    onSaveThrottle: (Long) -> Unit,
    onSaveFolder: (String) -> Unit,
    onSaveConnections: (Int) -> Unit,
    onScheduleDownloads: (Long) -> Unit,
    onCancelSchedule: () -> Unit,
    onUpdateExtractor: () -> Unit
) {
    var limitInput by remember { mutableStateOf(if (currentSpeedLimit > 0) currentSpeedLimit.toString() else "") }
    var folderInput by remember { mutableStateOf(currentFolder) }
    var connections by remember { mutableStateOf(currentConnections) }
    var delayMinutes by remember { mutableStateOf(currentDelayMinutes.toLong()) }

    val scrollState = rememberScrollState()

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Settings & Automation", color = NeonCyan, fontWeight = FontWeight.Bold) },
        text = {
            Column(
                modifier = Modifier
                    .verticalScroll(scrollState)
                    .fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                // Section 1: Storage Location
                Text("DOWNLOAD STORAGE", color = NeonCyan, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                OutlinedTextField(
                    value = folderInput,
                    onValueChange = { folderInput = it },
                    label = { Text("Storage Directory") },
                    singleLine = false,
                    maxLines = 3,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = NeonCyan,
                        focusedLabelColor = NeonCyan
                    ),
                    modifier = Modifier.fillMaxWidth()
                )

                // Section 2: Default Connections
                Text("DEFAULT CONCURRENCY", color = NeonCyan, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                Text(
                    text = "Default Connections per Download: $connections",
                    color = TextSecondary,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace
                )
                Slider(
                    value = connections.toFloat(),
                    onValueChange = { connections = it.toInt() },
                    valueRange = 1f..32f,
                    steps = 30,
                    colors = SliderDefaults.colors(
                        thumbColor = NeonCyan,
                        activeTrackColor = NeonCyan
                    )
                )

                // Section 3: Bandwidth Limit
                Text("BANDWIDTH THROTTLE", color = NeonCyan, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                OutlinedTextField(
                    value = limitInput,
                    onValueChange = { limitInput = it.filter { ch -> ch.isDigit() } },
                    label = { Text("Speed Limit (KB/s, 0 = unlimited)") },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = NeonCyan,
                        focusedLabelColor = NeonCyan
                    ),
                    modifier = Modifier.fillMaxWidth()
                )

                // Section 4: Scheduled Background Downloads
                Text("WORKMANAGER BACKGROUND SCHEDULING", color = NeonCyan, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                Text(
                    text = "Runs paused/queued downloads in background with screen off.",
                    color = TextSecondary,
                    fontSize = 11.sp
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf(1L, 5L, 15L, 60L).forEach { mins ->
                        FilterChip(
                            selected = delayMinutes == mins,
                            onClick = { delayMinutes = mins },
                            label = { Text("${mins}m") }
                        )
                    }
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Button(
                        onClick = { onScheduleDownloads(delayMinutes * 60) },
                        colors = ButtonDefaults.buttonColors(containerColor = AlertAmber, contentColor = DarkNavy),
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("Schedule (${delayMinutes}m)", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    }
                    OutlinedButton(
                        onClick = onCancelSchedule,
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("Cancel", fontSize = 12.sp)
                    }
                }

                // Section 5: Extractor (yt-dlp) Update
                Text("MEDIA EXTRACTOR (YT-DLP)", color = NeonCyan, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                Button(
                    onClick = onUpdateExtractor,
                    enabled = !isUpdatingExtractor,
                    colors = ButtonDefaults.buttonColors(containerColor = DarkSlate, contentColor = NeonCyan),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    if (isUpdatingExtractor) {
                        CircularProgressIndicator(modifier = Modifier.size(16.dp), color = NeonCyan, strokeWidth = 2.dp)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Updating Extractor…", fontSize = 13.sp)
                    } else {
                        Icon(Icons.Default.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Update yt-dlp Extractor", fontSize = 13.sp)
                    }
                }
                val ctx = androidx.compose.ui.platform.LocalContext.current
                Button(
                    onClick = {
                        ctx.startActivity(android.content.Intent(ctx, com.downloadforge.app.CookieLoginActivity::class.java))
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = DarkSlate, contentColor = NeonCyan),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Sign in to sites (Instagram, TikTok, Facebook, YouTube)", fontSize = 13.sp)
                }
                Text(
                    "Needed for login-only posts. Sessions stay on this phone and are used only by yt-dlp.",
                    color = Color.Gray, fontSize = 11.sp
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val limit = limitInput.toLongOrNull() ?: 0L
                    onSaveThrottle(limit)
                    if (folderInput.isNotBlank()) {
                        onSaveFolder(folderInput.trim())
                    }
                    onSaveConnections(connections)
                    onDismiss()
                },
                colors = ButtonDefaults.buttonColors(containerColor = NeonCyan, contentColor = DarkNavy)
            ) {
                Text("Save", fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Close", color = TextSecondary)
            }
        },
        containerColor = DarkSlate
    )
}

/** One row per quality, like the browser menu; nothing is downloaded until a row is tapped. */
@Composable
fun QualityDialog(
    prompt: DownloadViewModel.QualityPrompt,
    onPick: (com.downloadforge.app.extractor.QualityOptions.Option) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text("Choose quality", color = NeonCyan, fontWeight = FontWeight.Bold)
                Text(prompt.probe.title, color = TextSecondary, fontSize = 13.sp, maxLines = 2)
            }
        },
        text = {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.heightIn(max = 420.dp)) {
                items(prompt.probe.options) { option ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .border(1.dp, NeonCyan.copy(alpha = 0.35f), RoundedCornerShape(10.dp))
                            .clickable { onPick(option) }
                            .padding(horizontal = 14.dp, vertical = 12.dp)
                    ) {
                        Icon(
                            if (option.audioOnly) Icons.Default.MusicNote else Icons.Default.Movie,
                            contentDescription = null,
                            tint = NeonCyan,
                            modifier = Modifier.size(22.dp)
                        )
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(option.label, color = TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                            Text(option.detail, color = TextSecondary, fontSize = 12.sp)
                        }
                        Icon(Icons.Default.Download, contentDescription = "Download ${option.label}", tint = NeonCyan)
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel", color = TextSecondary) }
        },
        containerColor = DarkSlate
    )
}

@Composable
fun PlaylistDialog(
    prompt: DownloadViewModel.PlaylistPrompt,
    onConfirm: (Set<Int>, String, Boolean) -> Unit,
    onDismiss: () -> Unit
) {
    val total = prompt.playlist.entries.size
    var rangeText by remember { mutableStateOf("") }
    var selectedIndices by remember {
        mutableStateOf(prompt.playlist.entries.mapIndexedNotNull { i, e ->
            if (e.unavailableReason.isNullOrBlank()) i + 1 else null
        }.toSet())
    }
    var numberFiles by remember { mutableStateOf(true) }
    var selectedQuality by remember { mutableStateOf<String?>(null) }

    val qualityRules = listOf("2160p", "1440p", "1080p", "720p", "480p", "360p", "Audio only")

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text("Download Playlist", color = NeonCyan, fontWeight = FontWeight.Bold)
                Text(prompt.playlist.title, color = TextPrimary, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text("$total videos • ${selectedIndices.size} selected", color = TextSecondary, fontSize = 12.sp)
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.heightIn(max = 480.dp)) {
                // Range & Select buttons
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = rangeText,
                        onValueChange = {
                            rangeText = it
                            val parsed = com.downloadforge.app.extractor.PlaylistOptions.parseRangeString(it, total)
                            if (parsed.isNotEmpty()) {
                                selectedIndices = parsed.filter { idx ->
                                    prompt.playlist.entries.getOrNull(idx - 1)?.unavailableReason.isNullOrBlank()
                                }.toSet()
                            }
                        },
                        placeholder = { Text("e.g. 1-10, 15", fontSize = 12.sp, color = TextSecondary) },
                        modifier = Modifier.weight(1f),
                        singleLine = true,
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = NeonCyan,
                            unfocusedBorderColor = TextSecondary.copy(alpha = 0.5f),
                            focusedTextColor = TextPrimary,
                            unfocusedTextColor = TextPrimary
                        )
                    )
                    TextButton(onClick = {
                        selectedIndices = prompt.playlist.entries.mapIndexedNotNull { i, e ->
                            if (e.unavailableReason.isNullOrBlank()) i + 1 else null
                        }.toSet()
                    }) {
                        Text("All", color = NeonCyan, fontSize = 12.sp)
                    }
                    TextButton(onClick = { selectedIndices = emptySet() }) {
                        Text("None", color = TextSecondary, fontSize = 12.sp)
                    }
                }

                // Number files checkbox
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.clickable { numberFiles = !numberFiles }) {
                    Checkbox(
                        checked = numberFiles,
                        onCheckedChange = { numberFiles = it },
                        colors = CheckboxDefaults.colors(checkedColor = NeonCyan)
                    )
                    Text("Number files (001 - Title)", color = TextPrimary, fontSize = 13.sp)
                }

                // Quality Rule header
                Text("Quality rule (applied to all videos):", color = TextSecondary, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)

                // Quality list
                LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.heightIn(max = 200.dp)) {
                    items(qualityRules) { rule ->
                        val isSelected = selectedQuality == rule
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .border(
                                    1.dp,
                                    if (isSelected) NeonCyan else NeonCyan.copy(alpha = 0.25f),
                                    RoundedCornerShape(8.dp)
                                )
                                .background(if (isSelected) NeonCyan.copy(alpha = 0.15f) else Color.Transparent)
                                .clickable { selectedQuality = rule }
                                .padding(horizontal = 12.dp, vertical = 8.dp)
                        ) {
                            RadioButton(
                                selected = isSelected,
                                onClick = { selectedQuality = rule },
                                colors = RadioButtonDefaults.colors(selectedColor = NeonCyan)
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(rule, color = if (isSelected) NeonCyan else TextPrimary, fontWeight = if (isSelected) FontWeight.Bold else FontWeight.Normal)
                        }
                    }
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val q = selectedQuality
                    if (q != null && selectedIndices.isNotEmpty()) {
                        onConfirm(selectedIndices, q, numberFiles)
                    }
                },
                enabled = selectedQuality != null && selectedIndices.isNotEmpty(),
                colors = ButtonDefaults.buttonColors(containerColor = NeonCyan, contentColor = DarkNavy)
            ) {
                Text("Download (${selectedIndices.size})", fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel", color = TextSecondary) }
        },
        containerColor = DarkSlate
    )
}
