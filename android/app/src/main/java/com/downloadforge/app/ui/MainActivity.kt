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
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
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
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MainScreen(viewModel: DownloadViewModel) {
    val downloads by viewModel.downloads.collectAsState()
    val activeProgress by viewModel.activeProgress.collectAsState()
    val selectedTab by viewModel.selectedTab.collectAsState()
    val speedLimit by viewModel.globalSpeedLimitKbps.collectAsState()
    val errorMessage by viewModel.errorMessage.collectAsState()

    var showAddDialog by remember { mutableStateOf(false) }
    var showSettingsDialog by remember { mutableStateOf(false) }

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
                            onRemove = { viewModel.removeDownload(job.id, false) }
                        )
                    }
                }
            }
        }

        // Add Download Dialog
        if (showAddDialog) {
            AddDownloadDialog(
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
                onDismiss = { showSettingsDialog = false },
                onSave = { newLimit ->
                    viewModel.setSpeedLimit(newLimit)
                    showSettingsDialog = false
                }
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
    onRemove: () -> Unit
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
                }
                IconButton(onClick = onRemove) {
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
    onDismiss: () -> Unit,
    onAdd: (url: String, filename: String?, connections: Int, startNow: Boolean) -> Unit
) {
    var url by remember { mutableStateOf("") }
    var filename by remember { mutableStateOf("") }
    var connections by remember { mutableStateOf(8) }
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
    onDismiss: () -> Unit,
    onSave: (Long) -> Unit
) {
    var limitInput by remember { mutableStateOf(if (currentSpeedLimit > 0) currentSpeedLimit.toString() else "") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Bandwidth Throttle", color = NeonCyan, fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Set global speed limit in KB/s (0 or empty = unlimited):",
                    color = TextSecondary,
                    fontSize = 13.sp
                )
                OutlinedTextField(
                    value = limitInput,
                    onValueChange = { limitInput = it.filter { ch -> ch.isDigit() } },
                    label = { Text("Speed Limit (KB/s)") },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = NeonCyan,
                        focusedLabelColor = NeonCyan
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val limit = limitInput.toLongOrNull() ?: 0L
                    onSave(limit)
                },
                colors = ButtonDefaults.buttonColors(containerColor = NeonCyan, contentColor = DarkNavy)
            ) {
                Text("Save", fontWeight = FontWeight.Bold)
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
