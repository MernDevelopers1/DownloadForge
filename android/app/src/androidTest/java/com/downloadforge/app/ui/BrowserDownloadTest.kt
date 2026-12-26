package com.downloadforge.app.ui

import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import com.downloadforge.app.ui.screens.MediaDownloadButton
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.hasTestTag
import androidx.core.view.allViews
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.downloadforge.app.extractor.InstagramMedia
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.ui.screens.BrowserScreen
import com.downloadforge.app.ui.screens.configureBrowser
import com.downloadforge.app.ui.screens.findPageMedia
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.download_jni.AndroidDownloadEngine
import java.io.File
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference

@RunWith(AndroidJUnit4::class)
class BrowserDownloadTest {
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()
    private val pdf = "https://www.w3.org/WAI/ER/tests/xhtml/testfiles/resources/pdf/dummy.pdf"
    private val pdfHash = "3DF79D34ABBCA99308E79CB94461C1893582604D68329A41FD4BEC1885E6ADB4"

    private fun snapshot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("browserPreview") != "true") return
        val target = InstrumentationRegistry.getInstrumentation().targetContext
        val image = rule.onNodeWithTag("browser-screen").captureToImage().asAndroidBitmap()
        File(target.cacheDir, "browser-$name.png").outputStream().use {
            image.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    @Test fun homeAndTabs() {
        showBrowser(AtomicReference(""))
        rule.onNodeWithText("Instagram").assertIsDisplayed()
        snapshot("dark")
        rule.onNodeWithContentDescription("New tab").performClick()
        rule.onNodeWithText("2").assertIsDisplayed()
        rule.onNodeWithTag("browser-tabs").performClick()
        rule.onNodeWithText("Open tabs").assertIsDisplayed()
        rule.onNodeWithText("New tab").performClick()
        rule.onNodeWithText("3").assertIsDisplayed()
    }

    @Test fun lightHomeAndHelp() {
        rule.setContent {
            DownloadForgeTheme(Appearance.LIGHT) {
                BrowserScreen(Modifier, null, {}, {}, {}, { _, _, _, _ -> error("No automatic downloads") })
            }
        }
        snapshot("light")
        rule.onNodeWithText("Download from a website").performScrollTo().performClick()
        rule.onNodeWithText("Save an image").assertIsDisplayed()
    }

    private fun showBrowser(loaded: AtomicReference<String>) {
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                BrowserScreen(Modifier, null, loaded::set, {}, { error("Unexpected handoff") },
                    { _, _, _, _ -> error("No automatic download") })
            }
        }
    }

    @Test fun rejectsLocalSchemesBeforeLoading() {
        val loaded = AtomicReference("")
        showBrowser(loaded)
        rule.onNodeWithTag("browser-address").performTextReplacement("file:///sdcard/")
        rule.onNodeWithText("Go").performClick()
        rule.onNodeWithText("Enter a public website address or a search.").assertIsDisplayed()
        assertEquals("", loaded.get())
    }

    private fun requireNetworkOptIn() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("publicNetwork") == "true")
    }

    @Test fun openExamplePage() {
        requireNetworkOptIn()
        val loaded = AtomicReference("")
        showBrowser(loaded)
        rule.onNodeWithTag("browser-address").performTextReplacement("https://example.org/")
        rule.onNodeWithText("Go").performClick()
        rule.waitUntil(30000) { loaded.get() == "https://example.org/" }
        rule.onNodeWithText("Find media").assertIsDisplayed()
        rule.onNodeWithContentDescription("Browser home").performClick()
        rule.onNodeWithText("Quick access").assertIsDisplayed()
    }

    @Test fun switchBackToWebsiteAndCloseIt() {
        requireNetworkOptIn()
        val loaded = AtomicReference("")
        showBrowser(loaded)
        rule.onNodeWithTag("browser-address").performTextReplacement("example.org")
        rule.onNodeWithText("Go").performClick()
        rule.waitUntil(30000) { loaded.get() == "https://example.org/" }
        rule.onNodeWithTag("browser-tabs").performClick()
        rule.onNodeWithText("New tab").performClick()
        rule.onNodeWithText("Quick access").assertIsDisplayed()
        rule.onNodeWithTag("browser-tabs").performClick()
        rule.onNodeWithText("example.org").performClick()
        rule.onNodeWithText("Find media").assertIsDisplayed()
        rule.onNodeWithTag("browser-tabs").performClick()
        rule.onNodeWithContentDescription("Close example.org").performClick()
        rule.onNodeWithText("Start page").performClick()
        rule.onNodeWithText("1").assertIsDisplayed()
    }

    @Test fun extractsDeclaredMediaWithoutLoadingRemoteContent() {
        val found = AtomicReference<List<String>>()
        val web = rule.runOnUiThread {
            android.webkit.WebView(InstrumentationRegistry.getInstrumentation().targetContext).apply {
                configureBrowser(this) { _, _, _ -> error("No automatic download") }
                val html = """
                    <meta property="og:video" content="https://cdn.example.org/clip.mp4">
                    <meta property="og:video:url" content="https://cdn.example.org/clip.mp4">
                    <video preload="none" src="blob:https://example.org/temporary"></video>
                    <video preload="none"><source src="https://cdn.example.org/video.webm"></video>
                    <audio preload="none" src="https://127.0.0.1/local.mp3"></audio>
                    <video preload="none" src="https://example.org/list.m3u8"></video>
                """.trimIndent()
                webViewClient = object : android.webkit.WebViewClient() {
                    override fun shouldInterceptRequest(view: android.webkit.WebView, request: android.webkit.WebResourceRequest): android.webkit.WebResourceResponse {
                        val content = if (request.isForMainFrame) html else ""
                        return android.webkit.WebResourceResponse("text/html", "utf-8", content.byteInputStream())
                    }
                    override fun onPageFinished(view: android.webkit.WebView, url: String?) {
                        findPageMedia(view) { _, scan -> found.set(scan.items.map { it.url }) }
                    }
                }
                loadUrl("https://example.org/post")
            }
        }
        try {
            rule.setContent { androidx.compose.ui.viewinterop.AndroidView(factory = { web }) }
            rule.waitUntil(15000) { found.get() != null }
            assertEquals(listOf("https://cdn.example.org/video.webm", "https://cdn.example.org/clip.mp4"), found.get())
        } finally {
            rule.runOnUiThread { web.destroy() }
        }
    }

    @Test fun publicVideoButton() = verifyMediaButton(
        "https://www.w3.org/2010/05/video/mediaevents.html", "Video"
    )

    @Test fun publicAudioButton() = verifyMediaButton(
        "https://mdn.github.io/learning-area/html/multimedia-and-embedding/video-and-audio-content/multiple-audio-formats.html", "Audio"
    )

    private fun verifyMediaButton(url: String, type: String) {
        requireNetworkOptIn()
        showBrowser(AtomicReference(""))
        rule.onNodeWithTag("browser-address").performTextReplacement(url)
        rule.onNodeWithText("Go").performClick()
        rule.waitUntil(30000) { rule.onAllNodes(hasTestTag("media-download")).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag("media-download").performClick()
        rule.waitUntil(5000) {
            rule.onAllNodes(hasText(type, substring = true)).fetchSemanticsNodes().isNotEmpty()
        }
        rule.onNodeWithContentDescription("Close panel").performClick()
    }

    private fun awaitPlayerLayout(web: android.webkit.WebView) {
        rule.waitUntil(10000) { rule.runOnUiThread { web.progress == 100 && web.height > 0 } }
        rule.mainClock.advanceTimeBy(2600)
    }

    @Test fun playerButtonsSelectOnlyTheirOwnClip() {
        requireNetworkOptIn()
        val loaded = AtomicReference("")
        val selected = AtomicReference<String>()
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                BrowserScreen(Modifier, "https://example.org/", loaded::set, {}, selected::set) { _, _, _, _ ->
                    error("Unexpected download")
                }
            }
        }
        rule.waitUntil(30000) { loaded.get() == "https://example.org/" }
        val web = rule.runOnIdle {
            rule.activity.window.decorView.allViews.filterIsInstance<android.webkit.WebView>().first()
        }
        fun load(url: String, html: String) {
            rule.runOnUiThread {
                web.loadDataWithBaseURL(url, """
                    <meta name="viewport" content="width=device-width">
                    <style>body{margin:12px;color:white;background:#131626}
                    video{display:block;width:100%;height:25vh;background:#263450;border-radius:12px}
                    article{margin-bottom:16px}audio{width:100%}</style>
                    $html
                """.trimIndent(), "text/html", "utf-8", url)
            }
            rule.waitUntil(10000) { loaded.get() == url }
        }
        fun button(n: Int) = rule.onNodeWithTag("player-download-$n")
        fun visible(n: Int) = rule.onAllNodes(hasTestTag("player-download-$n")).fetchSemanticsNodes().isNotEmpty()
        load("https://example.org/players", """
            <article>First clip<video controls preload="none" src="https://example.org/first.mp4"></video></article>
            <article>Second clip<video controls preload="none"><source src="https://example.org/second.mp4"></video></article>
            <div style="height:56px">Audio</div><audio controls preload="none" src="https://example.org/sound.mp3"></audio>
            <video hidden style="display:none" preload="none" src="https://example.org/hidden.mp4"></video>
            <div style="height:1500px"></div>
        """)
        awaitPlayerLayout(web)
        rule.waitUntil(12000) { visible(2) }
        button(0).assertIsDisplayed()
        button(1).assertIsDisplayed()
        button(2).assertIsDisplayed()
        assertTrue(!visible(3))
        snapshot("players")
        button(1).performClick()
        rule.waitUntil(5000) { rule.onAllNodes(hasText("second.mp4", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        assertTrue(rule.onAllNodes(hasText("first.mp4", substring = true)).fetchSemanticsNodes().isEmpty())
        rule.onNodeWithText("Video  /  MP4").performClick()
        rule.onNodeWithText("second.mp4").assertIsDisplayed()
        rule.onNodeWithText("Cancel").performClick()
        rule.waitUntil(10000) { visible(2) }
        button(2).performClick()
        rule.waitUntil(5000) { rule.onAllNodes(hasText("Audio  /  MP3")).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithContentDescription("Close panel").performClick()
        rule.waitUntil(10000) { visible(1) }
        rule.runOnUiThread { web.evaluateJavascript("scrollTo(0,document.body.scrollHeight)", null) }
        rule.waitUntil(5000) { !visible(0) }
        rule.mainClock.advanceTimeBy(2400)
        assertTrue(!visible(0))
        load("https://example.org/frames", """
            <video controls preload="none" src="https://example.org/visible.mp4"></video>
            <video controls preload="none" style="opacity:0" src="https://example.org/transparent.mp4"></video>
        """)
        rule.waitUntil(10000) { visible(0) }
        assertTrue(!visible(1))
        assertEquals(null, selected.get())
    }

    @Test fun feedButtonsUseOnlyTheMatchingPost() {
        val result = AtomicReference<String>()
        val url = "https://x.com/home"
        val web = rule.runOnUiThread {
            android.webkit.WebView(rule.activity).apply {
                configureBrowser(this) { _, _, _ -> error("No automatic download") }
                webViewClient = object : android.webkit.WebViewClient() {
                    override fun shouldInterceptRequest(view: android.webkit.WebView, request: android.webkit.WebResourceRequest) =
                        android.webkit.WebResourceResponse("text/plain", "utf-8", "".byteInputStream())
                }
                loadDataWithBaseURL(url, """
                    <meta name="viewport" content="width=device-width">
                    <style>video{display:block;width:100%;height:24vh}</style>
                    <article><a href="/nasa/status/123">First</a><video controls></video></article>
                    <article><a href="/nasa/status/456">Second</a><video controls></video></article>
                    <a href="/nasa/status/789/video/1"><img style="display:block;width:168px;height:104px" alt="Third"></a>
                    <article><a href="https://other.example.org/">Unrelated</a><video controls></video></article>
                """.trimIndent(), "text/html", "utf-8", url)
            }
        }
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                Box(Modifier.fillMaxSize()) {
                    androidx.compose.ui.viewinterop.AndroidView(factory = { web }, modifier = Modifier.fillMaxSize())
                    MediaDownloadButton(web, url, { result.set(it.lookup) }) { error("Wrong button") }
                }
            }
        }
        awaitPlayerLayout(web)
        rule.waitUntil(10000) { rule.onAllNodes(hasTestTag("player-download-1")).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag("player-download-1").performClick()
        rule.waitUntil(5000) { result.get() != null }
        assertEquals("https://x.com/nasa/status/456", result.get())
        rule.onNodeWithTag("player-download-2").performClick()
        rule.waitUntil(5000) { result.get() == "https://x.com/nasa/status/789/video/1" }
        assertTrue(rule.onAllNodes(hasTestTag("player-download-3")).fetchSemanticsNodes().isEmpty())
        rule.runOnUiThread {
            web.evaluateJavascript("""
                const dialog = document.createElement('div');
                dialog.setAttribute('role','dialog');
                dialog.style.cssText = 'position:fixed;inset:0;z-index:10';
                document.body.appendChild(dialog);
            """.trimIndent(), null)
        }
        rule.mainClock.advanceTimeBy(2500)
        rule.waitUntil(5000) { rule.onAllNodes(hasTestTag("player-download-0")).fetchSemanticsNodes().isEmpty() }
        rule.runOnUiThread { web.destroy() }
    }

    @Test fun detectsLateAudioAndVideoAndReviewsBeforeDownload() {
        requireNetworkOptIn()
        val loaded = AtomicReference("")
        showBrowser(loaded)
        rule.onNodeWithTag("browser-address").performTextReplacement("example.org")
        rule.onNodeWithText("Go").performClick()
        rule.waitUntil(30000) { loaded.get() == "https://example.org/" }
        val web = rule.runOnIdle {
            rule.activity.window.decorView.allViews.filterIsInstance<android.webkit.WebView>().first()
        }
        rule.waitUntil(15000) { rule.runOnUiThread { web.progress == 100 } }
        // A self-contained test document with no remote media requests.
        rule.runOnUiThread {
            web.loadDataWithBaseURL("https://example.org/player", """
                <meta name="viewport" content="width=device-width">
                <style>body{margin:24px;background:#131626;color:white;font:16px sans-serif}
                article{padding:24px;border-radius:20px;background:#252b49;margin:20px 0}
                small{color:#adb7ff}h2{margin:8px 0}p{color:#ced2e0}</style>
                <small>DOWNLOADFORGE / TEST PAGE</small><h1>Media library</h1>
                <article><small>VIDEO</small><h2>Morning skies</h2><p>MP4</p></article>
                <article><small>AUDIO</small><h2>Field recording</h2><p>MP3</p></article>
            """.trimIndent(), "text/html", "utf-8", "https://example.org/player")
        }
        rule.waitUntil(15000) { loaded.get() == "https://example.org/player" }
        rule.waitUntil(15000) { rule.runOnUiThread { web.progress == 100 && web.url == "https://example.org/player" } }
        fun detected() = rule.onAllNodes(hasTestTag("media-download")).fetchSemanticsNodes().isNotEmpty()
        assertTrue(!detected())
        rule.runOnUiThread {
            web.evaluateJavascript("""
                document.body.insertAdjacentHTML('beforeend',
                    '<video hidden preload="none" src="https://example.org/skies.mp4"></video>' +
                    '<audio hidden preload="none" src="https://example.org/field.mp3"></audio>')
            """.trimIndent(), null)
        }
        val found = AtomicReference<Int>()
        rule.runOnUiThread { findPageMedia(web) { _, scan -> found.set(scan.count) } }
        rule.waitUntil(5000) { found.get() != null }
        assertEquals(2, found.get())
        rule.mainClock.advanceTimeBy(2600)
        rule.waitUntil(10000) { detected() }
        rule.onNodeWithTag("media-download").assertIsDisplayed()
        snapshot("media")
        val button = rule.onNodeWithTag("media-download")
        val before = button.fetchSemanticsNode().boundsInRoot.top
        button.performTouchInput { swipeUp() }
        rule.waitForIdle()
        assertTrue(button.fetchSemanticsNode().boundsInRoot.top < before)
        rule.onNodeWithTag("media-download").performClick()
        rule.onNodeWithText("Video  /  MP4").assertIsDisplayed()
        rule.onNodeWithText("Audio  /  MP3").performClick()
        rule.onNodeWithText("field.mp3").assertIsDisplayed()
        rule.onNodeWithText("Cancel").performClick()
        rule.mainClock.advanceTimeBy(2600)
        rule.waitUntil(10000) { detected() }
        rule.runOnUiThread { web.evaluateJavascript("document.querySelectorAll('video,audio').forEach(e=>e.remove())", null) }
        rule.mainClock.advanceTimeBy(2600)
        rule.waitUntil(10000) { !detected() }
    }

    @Test fun instagramFormatsBelongToTheOpenReelOnly() {
        val selected = AtomicReference<com.downloadforge.app.ui.screens.MediaScan>()
        val background = AtomicReference<com.downloadforge.app.ui.screens.MediaScan>()
        val page = "https://www.instagram.com/reel/Example_1/"
        val expected = "https://example.cdninstagram.com/match.mp4"
        val html = """
            <script type="application/json">{"items":[
              {"code":"Another","video_versions":[{"url":"https://example.cdninstagram.com/other.mp4"}]},
              {"code":"Example_1","has_audio":false,"video_versions":[
                {"width":720,"height":1280,"url":"$expected"},
                {"url":"$expected"},
                {"url":"https://cdninstagram.com.example.org/wrong.mp4"},
                {"url":"https://example.fbcdn.net/piece.mp4?bytestart=200"},
                {"url":"http://example.fbcdn.net/plain.mp4"}
              ]}
            ]}</script>
        """.trimIndent()
        val web = rule.runOnUiThread {
            android.webkit.WebView(InstrumentationRegistry.getInstrumentation().targetContext).apply {
                configureBrowser(this) { _, _, _ -> error("No automatic download") }
                settings.blockNetworkLoads = true
                webViewClient = object : android.webkit.WebViewClient() {
                    override fun onPageFinished(view: android.webkit.WebView, url: String?) {
                        findPageMedia(view, inspectPost = false) { _, scan -> background.set(scan) }
                        findPageMedia(view) { _, scan -> selected.set(scan) }
                    }
                }
                loadDataWithBaseURL(page, html, "text/html", "utf-8", page)
            }
        }
        try {
            rule.setContent { androidx.compose.ui.viewinterop.AndroidView(factory = { web }) }
            rule.waitUntil(10000) { background.get() != null && selected.get() != null }
            assertTrue(background.get().items.isEmpty())
            val result = selected.get()
            assertTrue(result.postVideo)
            assertTrue(result.items.single().silent)
            assertEquals(expected, result.items.single().url)
            assertEquals("Instagram_Example_1_720p.mp4", result.suggestedName(result.items.single()))
        } finally {
            rule.runOnUiThread { web.destroy() }
        }
    }


    @Test fun publicPdf() {
        requireNetworkOptIn()
        val request = AtomicReference<Triple<String, String, String>>()
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                BrowserScreen(Modifier, null, {}, {}, { error("Unexpected media lookup") }) {
                    url, name, ua, _ -> request.set(Triple(url, name, ua))
                }
            }
        }
        rule.onNodeWithTag("browser-address").performTextReplacement(pdf)
        rule.onNodeWithText("Go").performClick()
        rule.waitUntil(30000) {
            rule.onAllNodes(hasText("Download file?")).fetchSemanticsNodes().isNotEmpty()
        }
        assertTrue(request.get() == null)
        rule.onNodeWithText("Download").performClick()
        rule.waitForIdle()
        val (url, name, ua) = requireNotNull(request.get())
        assertTrue(url == pdf)
        assertEquals("dummy.pdf", name)
        assertTrue(ua.isNotBlank())
        checkDownload(url, pdfHash, org.json.JSONObject().put("User-Agent", ua).toString())
    }

    /** Exercise WebView's actual response handling independently of a visible Compose window. */
    @Test fun gitInstallerRedirectKeepsExeName() = checkInstallerName(
        "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/Git-2.56.1.2-64-bit.exe",
        "Git-2.56.1.2-64-bit.exe"
    )

    @Test fun microsoftInstallerKeepsExeName() = checkInstallerName(
        "https://get.microsoft.com/installer/download/9PLM9XGG6VKS", "ChatGPT Installer.exe"
    )

    private fun checkInstallerName(link: String, expected: String) {
        requireNetworkOptIn()
        val result = AtomicReference<String>()
        // Use the WebView callback only. No installer is queued, saved or run.
        val web = rule.runOnUiThread {
            android.webkit.WebView(InstrumentationRegistry.getInstrumentation().targetContext).apply {
                configureBrowser(this) { url, disposition, mime ->
                    val target = requireNotNull(url)
                    val guess = android.webkit.URLUtil.guessFileName(target, disposition, mime)
                    result.set(com.downloadforge.app.extractor.BrowserLinks.downloadName(target, disposition, mime, guess))
                }
                webViewClient = android.webkit.WebViewClient()
                loadUrl(link)
            }
        }
        try {
            rule.waitUntil(45000) { result.get() != null }
            assertTrue("WebView installer name mismatch", result.get() == expected)
        } finally {
            rule.runOnUiThread { web.destroy() }
        }
    }

    @Test fun webViewPdfHandoff() {
        requireNetworkOptIn()
        val link = AtomicReference<String>()
        val web = rule.runOnUiThread {
            android.webkit.WebView(InstrumentationRegistry.getInstrumentation().targetContext).apply {
                configureBrowser(this) { url, _, _ -> link.set(url) }
                webViewClient = android.webkit.WebViewClient()
                loadUrl(pdf)
            }
        }
        try {
            rule.waitUntil(30000) { link.get() != null }
            assertTrue(link.get() == pdf)
            val ua = rule.runOnUiThread { web.settings.userAgentString }
            checkDownload(link.get(), pdfHash, org.json.JSONObject().put("User-Agent", ua).toString())
        } finally {
            rule.runOnUiThread { web.destroy() }
        }
    }

    @Test fun publicText() = checkDownload(
        "https://www.rfc-editor.org/rfc/rfc9110.txt",
        "21C1CDCE6AB0E5509B04D84A28000836C7A087CF786EFE6F04877EBFFF47232A"
    )

    @Test fun publicInstagramLookup() {
        requireNetworkOptIn()
        // Only exercise a fresh, signed-out debug installation. Don't use a personal session.
        assumeTrue(!com.downloadforge.app.CookieLoginActivity.cookiesFile(
            InstrumentationRegistry.getInstrumentation().targetContext
        ).exists())
        val reel = "https://www.instagram.com/reel/DfCzywPB9gC/"
        val lookup = runCatching { InstagramMedia.fetchPost(reel, null) }
        if (lookup.getOrNull()?.medias?.isNotEmpty() == true) return
        val http = Regex("HTTP [0-9]{3}").find(lookup.exceptionOrNull()?.message.orEmpty())?.value
        val probe = MediaExtractor.probe(reel)
        assertTrue("No anonymous formats. Media info: ${http ?: "unavailable"}", probe != null)
    }

    private fun checkDownload(url: String, hash: String, headers: String? = null) {
        requireNetworkOptIn()
        val cache = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val root = File(cache, "df-smoke-" + UUID.randomUUID())
        assertTrue(root.mkdir())
        val engine = AndroidDownloadEngine(root.absolutePath)
        try {
            val id = engine.addDownloadWithHeaders(url, url.substringAfterLast('/'), root.absolutePath, 2u, true, headers)
            engine.startDownload(id)
            rule.waitUntil(60000) { engine.getJobProgress(id)?.status in setOf("complete", "error") }
            val state = requireNotNull(engine.getJobProgress(id))
            assertEquals("complete", state.status)
            val bytes = File(requireNotNull(state.finalPath)).readBytes()
            val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
            assertEquals(hash, digest.joinToString("") { "%02X".format(it) })
        } finally {
            engine.close()
            root.deleteRecursively()
        }
    }
}
