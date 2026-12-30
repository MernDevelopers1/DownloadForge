package com.downloadforge.app.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.R
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.storage.DownloadStorageManager
import com.downloadforge.app.ui.components.CheckRow
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.DfLogo
import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.RowAction
import com.downloadforge.app.ui.model.Selection
import com.downloadforge.app.ui.screens.AddDownloadContent
import com.downloadforge.app.ui.screens.DetailActions
import com.downloadforge.app.ui.screens.DetailScreen
import com.downloadforge.app.ui.screens.DownloadsActions
import com.downloadforge.app.ui.screens.DownloadsScreen
import com.downloadforge.app.ui.screens.PermissionScreen
import com.downloadforge.app.ui.screens.QueuesScreen
import com.downloadforge.app.ui.screens.SettingsActions
import com.downloadforge.app.ui.screens.SettingsScreen
import com.downloadforge.app.ui.screens.SettingsUi
import com.downloadforge.app.ui.screens.shortFolder
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import com.downloadforge.app.ui.theme.LocalDfColours
import com.downloadforge.app.ui.theme.LocalDfDark
import com.downloadforge.app.ui.theme.dfColours
import com.downloadforge.app.ui.theme.navRoles
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import java.io.File

enum class Screen { DOWNLOADS, BROWSER, QUEUES, SETTINGS }

/** A request from outside the screen: the widget, a notification, a share. */
data class NavRequest(val add: Boolean = false, val paste: Boolean = false, val detailId: String? = null)

class MainActivity : ComponentActivity() {

    private val viewModel: DownloadViewModel by viewModels()
    private val requests = MutableStateFlow<NavRequest?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        val settings = AppSettings.get(this)
        val startDark = settings.appearance.value.isDark(
            (resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) ==
                android.content.res.Configuration.UI_MODE_NIGHT_YES
        )
        applySystemBars(startDark)
        super.onCreate(savedInstanceState)
        // The first frame already has the chosen theme's background (no flash of the other one).
        window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(dfColours(startDark).background.toArgb()))
        // Jobs cut off when Android killed the process continue here (Phase 10 review).
        DownloadForgeApplication.instance.resumeInterrupted(this)
        setContent {
            val appearance by settings.appearance.collectAsState()
            val dynamic by settings.dynamicColour.collectAsState()
            DownloadForgeTheme(appearance, dynamic) {
                val dark = LocalDfDark.current
                val bg = LocalDfColours.current.background
                SideEffect {
                    applySystemBars(dark)
                    window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(bg.toArgb()))
                }
                val asked by settings.permissionsAsked.collectAsState()
                var notifications by remember { mutableStateOf(notificationsGranted()) }
                val background = remember { backgroundAllowed() }
                if (!asked && (!notifications || !background)) {
                    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                        notifications = granted
                        if (!background) openBatterySettings()
                        settings.setPermissionsAsked()
                    }
                    PermissionScreen(
                        notificationsGranted = notifications,
                        backgroundAllowed = background,
                        onAllow = {
                            if (!notifications && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
                            } else {
                                if (!background) openBatterySettings()
                                settings.setPermissionsAsked()
                            }
                        },
                        onNotNow = { settings.setPermissionsAsked() }
                    )
                } else {
                    val request by requests.collectAsState()
                    DownloadForgeApp(viewModel, request, onRequestHandled = { requests.value = null })
                }
            }
        }
        if (savedInstanceState == null) handleIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        viewModel.onScreenShown()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    private fun applySystemBars(dark: Boolean) {
        val transparent = android.graphics.Color.TRANSPARENT
        val style = if (dark) SystemBarStyle.dark(transparent) else SystemBarStyle.light(transparent, transparent)
        enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
    }

    private fun notificationsGranted() = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun backgroundAllowed() = (getSystemService(Context.POWER_SERVICE) as PowerManager).isIgnoringBatteryOptimizations(packageName)

    /** The app's own settings page (Battery > Unrestricted); no extra permission needed. */
    private fun openBatterySettings() {
        try {
            startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        } catch (e: Exception) {
            android.util.Log.w("DownloadForge", "no app settings page: ${e.message}")
        }
    }

    private fun handleIntent(intent: Intent?) {
        intent ?: return
        intent.getStringExtra(EXTRA_SHARED_URL)?.let { url ->
            intent.removeExtra(EXTRA_SHARED_URL) // not again after a rotation or a return to the app
            val conns = DownloadStorageManager.getDefaultConnections(this)
            // Shared links are public-only (A5.15).
            viewModel.addDownload(url, null, conns, isPublicOnly = true, startImmediately = true)
        }
        intent.getStringExtra(EXTRA_OPEN_FILE)?.let { DownloadStorageManager.openFile(this, File(it)); intent.removeExtra(EXTRA_OPEN_FILE) }
        intent.getStringExtra(EXTRA_SHARE_FILE)?.let { DownloadStorageManager.shareFile(this, File(it)); intent.removeExtra(EXTRA_SHARE_FILE) }
        val add = intent.getBooleanExtra(EXTRA_ADD, false)
        val paste = intent.getBooleanExtra(EXTRA_PASTE, false)
        val detail = intent.getStringExtra(EXTRA_DETAIL)
        if (add || paste || detail != null) {
            requests.value = NavRequest(add = add || paste, paste = paste, detailId = detail)
            intent.removeExtra(EXTRA_ADD); intent.removeExtra(EXTRA_PASTE); intent.removeExtra(EXTRA_DETAIL)
        }
    }

    companion object {
        const val EXTRA_SHARED_URL = "com.downloadforge.app.SHARED_URL"
        const val EXTRA_ADD = "com.downloadforge.app.ADD"
        const val EXTRA_PASTE = "com.downloadforge.app.PASTE"
        const val EXTRA_DETAIL = "com.downloadforge.app.DETAIL"
        const val EXTRA_OPEN_FILE = "com.downloadforge.app.OPEN_FILE"
        const val EXTRA_SHARE_FILE = "com.downloadforge.app.SHARE_FILE"
    }
}

fun DownloadRow.file(): File = finalPath?.let(::File) ?: File(directory, name)

/** The whole app below the theme: phone (bottom bar) or tablet (rail and two panes) from 600 dp. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DownloadForgeApp(viewModel: DownloadViewModel, request: NavRequest?, onRequestHandled: () -> Unit) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val c = LocalDfColours.current
    val engineDownloads by viewModel.downloads.collectAsState()
    val ytdlpRuns by viewModel.ytdlpRuns.collectAsState()
    val playlistPending by viewModel.playlistPending.collectAsState()
    // Running videos first, then the engine's unfinished jobs, the playlist entries still to come,
    // and the finished ones (user request 2026-11-27: the whole playlist shows at once).
    val downloads = remember(engineDownloads, ytdlpRuns, playlistPending) {
        val (finished, open) = engineDownloads.partition { it.status == "complete" }
        ytdlpRuns + open + playlistPending + finished
    }
    val engineProgress by viewModel.activeProgress.collectAsState()
    val ytdlpProgress by viewModel.ytdlpProgress.collectAsState()
    val progress = remember(engineProgress, ytdlpProgress) { engineProgress + ytdlpProgress }
    val tab by viewModel.selectedTab.collectAsState()
    val query by viewModel.query.collectAsState()
    val searching by viewModel.searching.collectAsState()
    val rows = remember(downloads, progress) { DownloadRows.build(downloads, progress) }

    var screen by rememberSaveable { mutableStateOf(Screen.DOWNLOADS) }
    var detailId by rememberSaveable { mutableStateOf<String?>(null) }
    var addOpen by rememberSaveable { mutableStateOf(false) }
    var addPaste by rememberSaveable { mutableStateOf(false) }
    var deleteRow by remember { mutableStateOf<DownloadRow?>(null) }
    // Multi-select (user request 2026-11-27): ids of the picked rows; rows that disappear drop out.
    var selection by rememberSaveable(stateSaver = SelectionSaver) { mutableStateOf(emptySet<String>()) }
    val picked = Selection.rows(rows, selection)
    var deleteMany by remember { mutableStateOf<List<DownloadRow>?>(null) }

    LaunchedEffect(request) {
        val r = request ?: return@LaunchedEffect
        if (r.detailId != null) { screen = Screen.DOWNLOADS; detailId = r.detailId }
        if (r.add) { screen = Screen.DOWNLOADS; addOpen = true; addPaste = r.paste }
        onRequestHandled()
    }

    fun rowAction(row: DownloadRow) = when (row.action) {
        RowAction.PAUSE -> viewModel.pauseDownload(row.id)
        RowAction.START -> viewModel.startDownload(row.id)
        RowAction.OPEN -> DownloadStorageManager.openFile(context, row.file())
        RowAction.RETRY -> viewModel.retry(row.id)
        RowAction.STOP -> viewModel.pauseDownload(row.id)
    }
    val listActions = DownloadsActions(
        onTab = viewModel::setTab, onQuery = viewModel::setQuery, onSearch = viewModel::setSearching,
        onOpenRow = { detailId = it.id }, onRowAction = ::rowAction, onRemove = { deleteRow = it },
        onSelect = { selection = it },
        onStartSelected = {
            Selection.targets(rows, selection).start.forEach { if (it.action == RowAction.RETRY) viewModel.retry(it.id) else viewModel.startDownload(it.id) }
            selection = emptySet()
        },
        onPauseSelected = {
            Selection.targets(rows, selection).pause.forEach { viewModel.pauseDownload(it.id) }
            selection = emptySet()
        },
        onDeleteSelected = { deleteMany = Selection.targets(rows, selection).delete },
    )
    // Back leaves selection mode before it leaves the screen.
    BackHandler(enabled = picked.isNotEmpty() && screen == Screen.DOWNLOADS) { selection = emptySet() }

    // The open detail: live progress while running, else the engine's last snapshot (connections).
    val summary = downloads.find { it.id == detailId }
    LaunchedEffect(summary == null, downloads.isEmpty()) {
        // A deleted download closes its detail.
        if (detailId != null && summary == null && downloads.isNotEmpty()) detailId = null
    }
    val live = progress[detailId]
    val snapshot by produceState<uniffi.download_jni.AndroidJobProgress?>(null, detailId, summary?.status) {
        val id = detailId
        value = if (id == null || live != null) null else withContext(Dispatchers.IO) { viewModel.snapshot(id) }
    }
    val detailRow = summary?.let { DownloadRows.row(it, live ?: snapshot?.takeIf { s -> s.status == it.status }) }
    val detailActions = detailRow?.let { row ->
        DetailActions(
            onBack = { detailId = null },
            onPause = { viewModel.pauseDownload(row.id) },
            onStop = { rowAction(row) },
            onStart = { viewModel.startDownload(row.id) },
            onRetry = { viewModel.retry(row.id) },
            onOpen = { DownloadStorageManager.openFile(context, row.file()) },
            onShare = { DownloadStorageManager.shareFile(context, row.file()) },
            onCopyLink = {
                clipboard.setText(AnnotatedString(row.url))
                Toast.makeText(context, context.getString(R.string.link_copied), Toast.LENGTH_SHORT).show()
            },
            onDelete = { deleteRow = row },
        )
    }

    val settingsContent: @Composable (Modifier) -> Unit = { m -> SettingsPage(viewModel, m) }
    val queuesContent: @Composable (Modifier) -> Unit = { m ->
        val schedule by viewModel.settings.schedule.collectAsState()
        QueuesScreen(rows, schedule, viewModel::setSchedule, viewModel::startAll, viewModel::pauseAll, m)
    }

    // Keep tab history only in memory, never in saved instance state.
    val tabs = remember { com.downloadforge.app.ui.screens.BrowserTabs() }
    val browserContent: @Composable (Modifier) -> Unit = { modifier ->
        com.downloadforge.app.ui.screens.BrowserWorkspace(
            modifier, tabs, onPage = {},
            onExit = { screen = Screen.DOWNLOADS },
            onMedia = { url ->
                viewModel.addDownload(url, null, viewModel.defaultConnections.value, true, true, browserMedia = true)
            },
            onFile = viewModel::downloadBrowserFile
        )
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(c.background)) {
        if (maxWidth >= 600.dp) {
            // Board "MobTablet": rail, list, detail side by side.
            Row(Modifier.fillMaxSize().safeDrawingPadding()) {
                val nav = navRoles(c)
                NavigationRail(
                    containerColor = nav.container,
                    header = {
                        DfLogo(44.dp, Modifier.padding(top = 8.dp))
                        Spacer(Modifier.height(12.dp))
                        FloatingActionButton(
                            onClick = { screen = Screen.DOWNLOADS; addOpen = true; addPaste = false },
                            containerColor = c.primary, contentColor = c.onPrimary,
                            modifier = Modifier.testTag("rail-add")
                        ) { Icon(DfIcons.Plus, contentDescription = stringResource(R.string.add_download)) }
                    },
                    modifier = Modifier.testTag("nav-rail")
                ) {
                    for (s in Screen.entries) {
                        NavigationRailItem(
                            selected = s == screen, onClick = { screen = s },
                            icon = { Icon(navIcon(s), contentDescription = null) },
                            label = { Text(stringResource(navLabel(s))) },
                            colors = NavigationRailItemDefaults.colors(
                                selectedIconColor = nav.selectedIcon, selectedTextColor = nav.selectedLabel, indicatorColor = nav.indicator,
                                unselectedIconColor = nav.unselected, unselectedTextColor = nav.unselected
                            )
                        )
                    }
                }
                VerticalDivider(color = c.border)
                when (screen) {
                    Screen.DOWNLOADS -> {
                        DownloadsScreen(
                            rows, tab, query, searching, listActions,
                            Modifier.weight(0.45f).fillMaxHeight(), selectedId = detailId, showLogo = false, selection = selection
                        )
                        VerticalDivider(color = c.border)
                        Box(Modifier.weight(0.55f).fillMaxHeight().testTag("detail-pane")) {
                            if (detailRow != null && detailActions != null) {
                                DetailScreen(detailRow, detailActions, showBack = false)
                            } else {
                                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                    Icon(DfIcons.Download, contentDescription = null, tint = c.border, modifier = Modifier.size(72.dp))
                                }
                            }
                        }
                    }
                    Screen.BROWSER -> browserContent(Modifier.weight(1f))
                    Screen.QUEUES -> queuesContent(Modifier.weight(1f))
                    Screen.SETTINGS -> settingsContent(Modifier.weight(1f))
                }
            }
        } else if (detailRow != null && detailActions != null) {
            BackHandler { detailId = null }
            DetailScreen(detailRow, detailActions, Modifier.safeDrawingPadding())
        } else {
            Scaffold(
                containerColor = c.background,
                bottomBar = {
                    if (screen != Screen.BROWSER || tabs.current.url == null) {
                        val nav = navRoles(c)
                        NavigationBar(containerColor = nav.container, modifier = Modifier.testTag("nav-bar")) {
                            for (s in Screen.entries) {
                                NavigationBarItem(
                                    selected = s == screen, onClick = { screen = s },
                                    icon = { Icon(navIcon(s), contentDescription = null) },
                                    label = { Text(stringResource(navLabel(s))) },
                                    colors = NavigationBarItemDefaults.colors(
                                        selectedIconColor = nav.selectedIcon, selectedTextColor = nav.selectedLabel, indicatorColor = nav.indicator,
                                        unselectedIconColor = nav.unselected, unselectedTextColor = nav.unselected
                                    )
                                )
                            }
                        }
                    }
                },
                floatingActionButton = {
                    // While rows are selected, the selection bar takes the bottom of the list.
                    if (screen == Screen.DOWNLOADS && picked.isEmpty()) {
                        ExtendedFloatingActionButton(
                            onClick = { addOpen = true; addPaste = false },
                            containerColor = c.primary, contentColor = c.onPrimary,
                            icon = { Icon(DfIcons.Plus, contentDescription = null) },
                            text = { Text(stringResource(R.string.add), fontSize = 16.sp, fontWeight = FontWeight.SemiBold) },
                            modifier = Modifier.testTag("add-button")
                        )
                    }
                }
            ) { padding ->
                val m = Modifier.padding(padding)
                when (screen) {
                    Screen.DOWNLOADS -> DownloadsScreen(rows, tab, query, searching, listActions, m.statusBarsPadding(), selection = selection)
                    Screen.BROWSER -> browserContent(m)
                    Screen.QUEUES -> queuesContent(m.statusBarsPadding())
                    Screen.SETTINGS -> settingsContent(m.statusBarsPadding())
                }
            }
        }
    }

    if (addOpen) {
        val defaultConnections by viewModel.defaultConnections.collectAsState()
        val folder by viewModel.downloadDirectory.collectAsState()
        // Fully open at once: half open, its bottom sat under the system buttons (phone check).
        ModalBottomSheet(
            onDismissRequest = { addOpen = false }, containerColor = c.surface,
            sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ) {
            val pasted = remember(addPaste) { if (addPaste) clipboard.getText()?.text?.trim().orEmpty() else "" }
            AddDownloadContent(
                defaultConnections = defaultConnections,
                saveTo = shortFolder(folder, stringResource(R.string.folder_downloads)),
                initialUrl = pasted,
                onAdd = { url, name, conns, startNow ->
                    val hash = com.downloadforge.app.extractor.PublicMagnet.hash(url)
                    if (hash != null) {
                        com.downloadforge.app.service.YtDlpDownloadWorker.enqueueMagnet(context, hash)
                    } else {
                        viewModel.addDownload(url, name, conns, isPublicOnly = false, startImmediately = startNow)
                    }
                    addOpen = false
                }
            )
        }
    }

    deleteMany?.let { many ->
        DeleteManyDialog(many.size, onDismiss = { deleteMany = null }) { alsoFiles ->
            many.forEach { viewModel.removeDownload(it.id, deleteFile = alsoFiles) }
            if (many.any { it.id == detailId }) detailId = null
            selection = emptySet()
            deleteMany = null
        }
    }

    deleteRow?.let { row -> DeleteDialog(row, onDismiss = { deleteRow = null }) { alsoFile ->
        viewModel.removeDownload(row.id, deleteFile = alsoFile)
        if (detailId == row.id) detailId = null
        deleteRow = null
    } }

    Prompts(viewModel) { url ->
        tabs.open(url)
        detailId = null
        screen = Screen.BROWSER
    }
}

private fun navIcon(s: Screen) = when (s) {
    Screen.DOWNLOADS -> DfIcons.Download
    Screen.BROWSER -> DfIcons.Browser
    Screen.QUEUES -> DfIcons.Queues
    Screen.SETTINGS -> DfIcons.Settings
}

private fun navLabel(s: Screen) = when (s) {
    Screen.DOWNLOADS -> R.string.nav_downloads
    Screen.BROWSER -> R.string.nav_browser
    Screen.QUEUES -> R.string.nav_queues
    Screen.SETTINGS -> R.string.nav_settings
}

@Composable
private fun SettingsPage(viewModel: DownloadViewModel, modifier: Modifier) {
    val context = LocalContext.current
    val s = viewModel.settings
    val ui = SettingsUi(
        appearance = s.appearance.collectAsState().value,
        dynamicColour = s.dynamicColour.collectAsState().value,
        connections = viewModel.defaultConnections.collectAsState().value,
        speedLimitKbps = s.speedLimitKbps.collectAsState().value,
        maxParallel = s.maxParallel.collectAsState().value,
        folder = viewModel.downloadDirectory.collectAsState().value,
        resumeAtBoot = s.resumeAtBoot.collectAsState().value,
        sortIntoFolders = s.sortIntoFolders.collectAsState().value,
        speedInNotification = s.showSpeedInNotification.collectAsState().value,
        soundWhenFinished = s.soundWhenFinished.collectAsState().value,
        updatingExtractor = viewModel.isUpdatingExtractor.collectAsState().value,
    )
    SettingsScreen(
        ui,
        SettingsActions(
            onAppearance = s::setAppearance,
            onDynamicColour = s::setDynamicColour,
            onConnections = viewModel::setDefaultConnections,
            onSpeedLimit = viewModel::setSpeedLimit,
            onMaxParallel = viewModel::setMaxParallel,
            onFolder = viewModel::setDownloadDirectory,
            onResumeAtBoot = { enabled ->
                com.downloadforge.app.service.BootRecovery.setEnabled(context, enabled)
                s.setResumeAtBoot(enabled)
            },
            onSortIntoFolders = s::setSortIntoFolders,
            onSpeedInNotification = s::setShowSpeedInNotification,
            onSoundWhenFinished = s::setSoundWhenFinished,
            onSignIn = { context.startActivity(Intent(context, com.downloadforge.app.CookieLoginActivity::class.java)) },
            onUpdateExtractor = viewModel::updateExtractor,
        ),
        modifier
    )
}

/** Saves the multi-select across rotation and process death. */
private val SelectionSaver = androidx.compose.runtime.saveable.Saver<Set<String>, ArrayList<String>>(
    save = { ArrayList(it) }, restore = { it.toSet() }
)

@Composable
private fun DeleteManyDialog(count: Int, onDismiss: () -> Unit, onDelete: (alsoFiles: Boolean) -> Unit) {
    val c = LocalDfColours.current
    var alsoFiles by remember { mutableStateOf(true) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(androidx.compose.ui.res.pluralStringResource(R.plurals.delete_many_title, count, count)) },
        text = { CheckRow(stringResource(R.string.delete_also_files), alsoFiles, { alsoFiles = it }) },
        confirmButton = {
            TextButton(onClick = { onDelete(alsoFiles) }) { Text(stringResource(R.string.action_delete), color = c.dangerText, fontWeight = FontWeight.Bold) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
        modifier = Modifier.testTag("delete-many-dialog")
    )
}

@Composable
private fun DeleteDialog(row: DownloadRow, onDismiss: () -> Unit, onDelete: (alsoFile: Boolean) -> Unit) {
    val c = LocalDfColours.current
    var alsoFile by remember { mutableStateOf(true) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.delete_title, row.name), maxLines = 3) },
        text = { CheckRow(stringResource(R.string.delete_also_file), alsoFile, { alsoFile = it }) },
        confirmButton = {
            TextButton(onClick = { onDelete(alsoFile) }) { Text(stringResource(R.string.action_delete), color = c.dangerText, fontWeight = FontWeight.Bold) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
        modifier = Modifier.testTag("delete-dialog")
    )
}

/** The lookup spinner, the quality and playlist choices, duplicates, info and errors. */
@Composable
private fun Prompts(viewModel: DownloadViewModel, openBrowser: (String) -> Unit) {
    val c = LocalDfColours.current
    val errorMessage by viewModel.errorMessage.collectAsState()
    val browserFallback by viewModel.browserFallback.collectAsState()
    val infoMessage by viewModel.infoMessage.collectAsState()
    val qualityPrompt by viewModel.qualityPrompt.collectAsState()
    val playlistPrompt by viewModel.playlistPrompt.collectAsState()
    val videoOrPlaylist by viewModel.videoOrPlaylist.collectAsState()
    val duplicatePrompt by viewModel.duplicatePrompt.collectAsState()
    val lookingUp by viewModel.lookingUp.collectAsState()

    lookingUp?.let { url ->
        AlertDialog(
            onDismissRequest = {},
            title = { Text("Looking for qualities…") },
            text = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    CircularProgressIndicator(color = c.primary, modifier = Modifier.size(24.dp), strokeWidth = 3.dp)
                    Text(url, color = c.muted, fontSize = 12.sp, maxLines = 2)
                }
            },
            confirmButton = {}
        )
    }
    qualityPrompt?.let { QualityDialog(it, onPick = viewModel::chooseQuality, onDismiss = viewModel::cancelQuality) }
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
            dismissButton = { TextButton(onClick = { viewModel.chooseThisVideo(choice) }) { Text("This video") } }
        )
    }
    playlistPrompt?.let { prompt ->
        PlaylistDialog(prompt, onConfirm = { selected, quality, numberFiles -> viewModel.downloadPlaylist(prompt, selected, quality, numberFiles) }, onDismiss = viewModel::dismissPlaylist)
    }
    duplicatePrompt?.let { prompt ->
        AlertDialog(
            onDismissRequest = { viewModel.clearDuplicatePrompt() },
            title = { Text(prompt.title, fontWeight = FontWeight.Bold) },
            text = { Text("The file \"${prompt.existingFiles.firstOrNull().orEmpty()}\" already exists. Replace each existing file after its download succeeds, or keep numbered copies?") },
            confirmButton = {
                TextButton(onClick = { viewModel.confirmDuplicate(overwrite = true) }) {
                    Text("Overwrite", color = c.dangerText, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                Row {
                    TextButton(onClick = { viewModel.clearDuplicatePrompt() }) { Text(stringResource(R.string.action_cancel)) }
                    TextButton(onClick = { viewModel.confirmDuplicate(overwrite = false) }) { Text("Keep both", fontWeight = FontWeight.Bold) }
                }
            }
        )
    }
    infoMessage?.let { info ->
        AlertDialog(
            onDismissRequest = { viewModel.clearInfo() },
            title = { Text(stringResource(R.string.app_name)) },
            text = { Text(info) },
            confirmButton = { TextButton(onClick = { viewModel.clearInfo() }) { Text(stringResource(R.string.ok)) } }
        )
    }
    errorMessage?.let { error ->
        AlertDialog(
            onDismissRequest = { viewModel.clearError() },
            title = { Text(stringResource(R.string.app_name), color = c.warningText) },
            text = { Text(error) },
            dismissButton = {
                browserFallback?.let { url ->
                    TextButton(onClick = { viewModel.clearError(); openBrowser(url) }) {
                        Text(stringResource(R.string.browser_open))
                    }
                }
            },
            confirmButton = { TextButton(onClick = { viewModel.clearError() }) { Text(stringResource(R.string.ok)) } }
        )
    }
}
