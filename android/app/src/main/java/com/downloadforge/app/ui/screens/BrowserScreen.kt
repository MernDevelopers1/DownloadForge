package com.downloadforge.app.ui.screens

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.view.ViewGroup.LayoutParams
import android.webkit.*
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.downloadforge.app.ui.theme.DfControlShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.downloadforge.app.R
import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.theme.LocalDfColours
import java.net.URI

private data class FileChoice(val url: String, val name: String, val page: String?, val size: Long, val mime: String?)

@SuppressLint("SetJavaScriptEnabled")
internal fun configureBrowser(web: WebView, sizeHint: (Long) -> Unit = {}, offer: (String?, String?, String?) -> Unit) {
    // WebView treats a wrap-content height as unbounded when resolving CSS vh.
    web.layoutParams = LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT)
    web.settings.apply {
        javaScriptEnabled = true
        domStorageEnabled = true
        allowFileAccess = false
        allowContentAccess = false
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        javaScriptCanOpenWindowsAutomatically = false
        safeBrowsingEnabled = true
    }
    CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
    web.setDownloadListener { url, _, disposition, mime, size -> sizeHint(size); offer(url, disposition, mime) }
}

@Composable
fun BrowserScreen(
    modifier: Modifier,
    initialPage: String?,
    onPage: (String) -> Unit,
    onExit: () -> Unit,
    onMedia: (String) -> Unit,
    onFile: (String, String, String, String?) -> Unit
) {
    BrowserWorkspace(modifier, remember(initialPage) { BrowserTabs(initialPage) }, onPage, onExit, onMedia, onFile)
}

@Composable
internal fun BrowserWorkspace(
    modifier: Modifier, tabs: BrowserTabs, onPage: (String) -> Unit, onExit: () -> Unit,
    onMedia: (String) -> Unit, onFile: (String, String, String, String?) -> Unit
) {
    var showTabs by remember { mutableStateOf(false) }
    key(tabs.current) {
        CompositionLocalProvider(LocalContentColor provides LocalDfColours.current.text) {
            BrowserPage(modifier, tabs, { showTabs = true }, onPage, onExit, onMedia, onFile)
        }
    }
    if (showTabs) TabList(tabs) { showTabs = false }
}

@Composable
private fun BrowserPage(
    modifier: Modifier, tabs: BrowserTabs, showTabs: () -> Unit,
    onPage: (String) -> Unit, onExit: () -> Unit,
    onMedia: (String) -> Unit, onFile: (String, String, String, String?) -> Unit
) {
    val tab = tabs.current
    val initialPage = remember { tab.url }
    var help by remember { mutableStateOf(false) }
    val home = tab.url == null
    val context = LocalContext.current
    val colours = LocalDfColours.current
    val focus = LocalFocusManager.current
    var address by remember { mutableStateOf(initialPage.orEmpty()) }
    var page by remember { mutableStateOf<String?>(null) }
    var progress by remember { mutableIntStateOf(100) }
    var sizeHint by remember { mutableLongStateOf(-1L) }
    var forward by remember { mutableStateOf(false) }
    var problem by remember { mutableIntStateOf(0) }
    var choice by remember { mutableStateOf<FileChoice?>(null) }
    var sources by remember { mutableStateOf<MediaScan?>(null) }
    val web = remember(context) { WebView(context) }
    val reportPage by rememberUpdatedState(onPage)

    fun offer(url: String?, disposition: String? = null, mime: String? = null) {
        if (choice != null) return
        val target = BrowserLinks.networkUrl(url)
        if (target == null || BrowserLinks.manifest(target)) {
            problem = R.string.browser_unsupported
            return
        }
        val guess = URLUtil.guessFileName(target, disposition, mime)
        choice = FileChoice(target, BrowserLinks.downloadName(target, disposition, mime, guess), page, sizeHint, mime)
        sizeHint = -1L
    }

    fun navigate() {
        val target = BrowserLinks.address(address)
        if (target == null) {
            problem = R.string.browser_invalid
            return
        }
        focus.clearFocus()
        problem = 0
        web.loadUrl(target)
    }

    fun findMedia(manual: Boolean) {
        findPageMedia(web) { current, found ->
            if (choice == null) {
                // A player URL can be just one silent segment, an ad, or a low-quality
                // preview. Ask for the exact post's quality list instead.
                if (found.videoPage != null) onMedia(found.videoPage)
                else if (found.items.isNotEmpty() || found.player || found.post != null) sources = found
                else if (manual) onMedia(current)
            }
        }
    }

    DisposableEffect(web) {
        configureBrowser(web, { sizeHint = it }, ::offer)
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (!request.isForMainFrame) return false
                val blocked = BrowserLinks.networkUrl(request.url.toString()) == null
                if (blocked && request.hasGesture()) problem = R.string.browser_invalid
                return blocked
            }

            override fun onPageStarted(view: WebView, url: String?, icon: Bitmap?) {
                sources = null
                problem = 0
                page = null
                address = url.orEmpty()
                BrowserLinks.networkUrl(url)?.let { tab.url = it }
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, reload: Boolean) {
                BrowserLinks.networkUrl(url)?.let {
                    if (page != it) sources = null
                    address = it
                    page = it
                    tab.url = it
                    reportPage(it)
                }
                forward = view.canGoForward()
            }

            override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                if (request.isForMainFrame) {
                    problem = R.string.browser_load_error
                    page = null
                }
            }
        }
        web.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) { progress = newProgress }
        }
        web.setOnLongClickListener {
            val hit = web.hitTestResult
            when (hit.type) {
                WebView.HitTestResult.IMAGE_TYPE, WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE,
                WebView.HitTestResult.SRC_ANCHOR_TYPE -> {
                    offer(hit.extra)
                    true
                }
                else -> false
            }
        }
        val restored = tab.history?.let { web.restoreState(it) }
        tab.history = null
        if (restored == null) BrowserLinks.networkUrl(initialPage)?.let { web.loadUrl(it) }
        else {
            page = initialPage
            forward = web.canGoForward()
        }
        onDispose {
            if (tab.url != null && tab in tabs.items) {
                tab.history = android.os.Bundle().takeIf { web.saveState(it) != null }
            }
            web.stopLoading()
            web.setDownloadListener(null)
            web.setOnLongClickListener(null)
            web.webChromeClient = null
            web.webViewClient = WebViewClient()
            web.destroy()
        }
    }

    LaunchedEffect(tab.pendingUrl) {
        tab.pendingUrl?.let { target ->
            tab.pendingUrl = null
            web.loadUrl(target)
        }
    }

    fun goBack() {
        when {
            web.canGoBack() -> web.goBack()
            !home -> tabs.home()
            else -> onExit()
        }
    }
    BackHandler { goBack() }
    Column(modifier.fillMaxSize().background(colours.background).imePadding().testTag("browser-screen")) {
        if (home) {
            Row(Modifier.fillMaxWidth().background(colours.background).padding(start = 20.dp, end = 6.dp).heightIn(min = 56.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Text("Browser", Modifier.weight(1f), fontSize = 22.sp, fontWeight = FontWeight.Bold)
                IconButton(onClick = { tabs.open() }, enabled = tabs.canOpen) {
                    Icon(DfIcons.Plus, "New tab")
                }
                TabButton(tabs, showTabs)
            }
        } else {
            Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                AddressBar(address, { address = it }, false, ::navigate, Modifier.weight(1f))
                IconButton(onClick = { if (progress < 100) web.stopLoading() else web.reload() }) {
                    if (progress < 100) Icon(DfIcons.Close, "Stop loading")
                    else Icon(DfIcons.Retry, stringResource(R.string.browser_reload))
                }
                TabButton(tabs, showTabs)
            }
        }
        if (progress < 100) LinearProgressIndicator(progress = { progress / 100f }, modifier = Modifier.fillMaxWidth())
        if (problem != 0) {
            Row(Modifier.fillMaxWidth().background(colours.warningBg).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(problem), Modifier.weight(1f).padding(vertical = 12.dp),
                    color = colours.warningText, fontSize = 14.sp)
                IconButton(onClick = { problem = 0 }) { Icon(DfIcons.Close, "Dismiss", tint = colours.warningText) }
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (!home) {
                AndroidView(factory = { web }, modifier = Modifier.fillMaxSize())
                if (problem == 0 && choice == null && sources == null) {
                    page?.let { current ->
                        MediaDownloadButton(web, current, selectPlayer = { player ->
                            val target = player.lookup
                            when {
                                target == null -> sources = MediaScan(items = player.files)
                                target == com.downloadforge.app.extractor.InstagramMedia.lookupPost(current) ->
                                    findMedia(manual = false)
                                else -> onMedia(target)
                            }
                        }) { findMedia(manual = false) }
                    }
                }
            }
            if (home) {
                Box(Modifier.fillMaxSize().background(colours.background).background(Brush.verticalGradient(
                    listOf(colours.background, colours.hero.copy(alpha = .44f), colours.background), endY = with(androidx.compose.ui.platform.LocalDensity.current) { 248.dp.toPx() }
                ))) {
                    BrowserStart(navigate = { url ->
                        focus.clearFocus()
                        problem = 0
                        address = url
                        web.loadUrl(url)
                    }, addressField = { AddressBar(address, { address = it }, true, ::navigate, Modifier.fillMaxWidth()) },
                        onHelp = { help = true })
                }
            }
        }
        if (!home) PageTools(::goBack, web::goForward, forward, tabs::home,
            page != null && problem == 0, { findMedia(manual = true) }, onExit)
    }

    if (help) BrowserPanel("Download from a website", { help = false }) {
        ToolRow(DfIcons.Download, "Download files", "Tap a download link. Check the site and file name before you save.")
        ToolRow(DfIcons.Camera, "Save an image", "Press and hold an image or a direct file link.")
        ToolRow(DfIcons.Play, "Find media", "Tap the arrow on a video or above an audio player to save that clip. The movable arrow and Find media check the whole page.")
        Button(onClick = { help = false; onExit() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("View downloads")
        }
    }

    sources?.let { scan ->
        MediaChoices(scan, dismiss = { sources = null }, review = { url ->
            sources = null
            val name = scan.items.firstOrNull { it.url == url }?.let(scan::suggestedName)
            if (name != null) offer(url, "attachment; filename=$name", "video/mp4")
            else offer(url)
        }, more = {
            sources = null
            (scan.post ?: page)?.let(onMedia)
        })
    }

    choice?.let { file ->
        var name by remember(file) { mutableStateOf(file.name) }
        val safe = BrowserLinks.safeName(name)
        BrowserPanel(stringResource(R.string.browser_download), { choice = null }) {
            val uri = URI(file.url)
            val detail = listOfNotNull(file.size.takeIf { it > 0 }?.let { android.text.format.Formatter.formatFileSize(context, it) },
                file.mime?.substringBefore(';')?.takeUnless { it == "application/octet-stream" || it.isBlank() })
            ToolRow(DfIcons.Download, uri.host, if (detail.isEmpty()) "Direct file" else detail.joinToString("  /  "))
            Spacer(Modifier.height(6.dp))
            OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true,
                modifier = Modifier.fillMaxWidth(), shape = DfControlShape, isError = safe == null,
                label = { Text(stringResource(R.string.browser_filename)) })
            if (safe != null && safe != name) Text("Saved as $safe", fontSize = 13.sp, color = colours.muted)
            if (safe?.substringAfterLast('.')?.lowercase() in listOf("exe", "msi")) {
                Text("Windows installer. Save it here to transfer to your PC.", Modifier.padding(top = 8.dp),
                    color = colours.muted, fontSize = 13.sp)
            }
            Spacer(Modifier.height(20.dp))
            Button(enabled = safe != null, onClick = {
                val filename = safe ?: return@Button
                val cookie = if (BrowserLinks.sameHttpsOrigin(file.page, file.url)) {
                    CookieManager.getInstance().getCookie(file.url)
                } else null
                choice = null
                onFile(file.url, filename, web.settings.userAgentString, cookie)
            }, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp), shape = DfControlShape) {
                Icon(DfIcons.Download, null)
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.browser_save))
            }
            TextButton(onClick = { choice = null }, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.action_cancel), color = colours.text)
            }
        }
    }
}
