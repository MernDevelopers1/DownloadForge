package com.downloadforge.app.ui

import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.core.view.allViews
import androidx.test.platform.app.InstrumentationRegistry
import com.downloadforge.app.extractor.DownloadRouter
import com.downloadforge.app.extractor.InstagramMedia
import com.downloadforge.app.ui.screens.BrowserScreen
import com.downloadforge.app.ui.screens.MediaKind
import com.downloadforge.app.ui.screens.MediaScan
import com.downloadforge.app.ui.screens.findPageMedia
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import uniffi.download_jni.AndroidDownloadEngine
import java.io.File
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference

/** Explicit network opt-in, isolated package by default and disposable engine storage. */
class PublicMediaButtonTest {
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()
    private val instrument = InstrumentationRegistry.getInstrumentation()
    private val context = instrument.targetContext
    private data class Request(val url: String, val name: String, val ua: String)

    private fun report(message: String) {
        instrument.sendStatus(0, Bundle().apply { putString("mediaQA", message) })
    }

    @Test fun thirdReel() = exercise("https://www.instagram.com/reel/CDUMkliABpa/")
    @Test fun lookupReel() = exercise("https://www.instagram.com/reel/DfCzywPB9gC/")
    @Test fun spaceReel() = exercise("https://www.instagram.com/reel/Dg3UfOnvYZ7/")
    @Test fun launchReel() = exercise("https://www.instagram.com/reel/DWpN2Bwk0B0/")
    @Test fun secondReel() = exercise("https://www.instagram.com/reel/Chunk8-jurw/")
    @Test fun videoPost() = exercise("https://www.instagram.com/p/aye83DjauH/")
    @Test fun mdnAudio() = exercise("https://mdn.github.io/learning-area/html/multimedia-and-embedding/video-and-audio-content/multiple-audio-formats.html", true)
    @Test fun w3cVideo() = exercise("https://www.w3.org/2010/05/video/mediaevents.html")

    private fun exercise(link: String, audio: Boolean = false) {
        assumeTrue(InstrumentationRegistry.getArguments().getString("publicNetwork") == "true")
        val isolated = context.packageName == "com.downloadforge.app.debug.publicqa"
        val sessionTest = (isolated || context.packageName == "com.downloadforge.app.debug") &&
            InstrumentationRegistry.getArguments().getString("publicReelsWithSession") == "true" &&
            link.startsWith("https://www.instagram.com/reel/")
        assumeTrue(isolated || sessionTest)
        val lookup = AtomicReference<String>()
        val file = AtomicReference<Request>()
        val loaded = AtomicReference<String>()
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                BrowserScreen(Modifier, link, loaded::set, {}, lookup::set) { url, name, ua, _ ->
                    file.set(Request(url, name, ua))
                }
            }
        }
        val web = rule.runOnIdle { rule.activity.window.decorView.allViews.filterIsInstance<WebView>().first() }
        rule.waitUntil(45000) { loaded.get() != null && rule.runOnUiThread { web.progress == 100 } }
        val instagram = InstagramMedia.shortcode(link) != null
        fun arrow() = rule.onAllNodes(hasTestTag("media-download")).fetchSemanticsNodes().isNotEmpty()
        rule.mainClock.advanceTimeBy(3000)
        rule.waitUntil(15000) { arrow() }
        rule.waitForIdle()

        val scan = AtomicReference<MediaScan>()
        rule.runOnUiThread {
            findPageMedia(web) { _, result -> scan.set(result) }
        }
        rule.waitUntil(8000) { scan.get() != null }
        val result = scan.get()
        if (sessionTest) {
            assertEquals(InstagramMedia.shortcode(link), InstagramMedia.shortcode(loaded.get()))
        }
        val button = arrow()
        report("button=$button player=${result.player} direct=${result.count} matched=${result.postVideo} post=${InstagramMedia.shortcode(loaded.get()) != null}")
        assertNull(file.get())
        assertTrue("Missing media button", button)
        rule.onNodeWithTag("media-download").performClick()
        rule.waitUntil(8000) { rule.onAllNodes(hasContentDescription("Close panel")).fetchSemanticsNodes().isNotEmpty() }
        rule.waitForIdle()
        val kind = if (audio) MediaKind.AUDIO else MediaKind.VIDEO
        if (result.items.none { it.kind == kind }) {
            assertTrue(instagram)
            val label = if (result.count == 0) "Check Instagram post" else "Check page for more"
            rule.onNodeWithText(label).performScrollTo().performClick()
            rule.waitUntil(5000) { lookup.get() != null }
            report("lookup post=${InstagramMedia.shortcode(lookup.get()) != null}")
            assertTrue("Expected original post", instagram && InstagramMedia.shortcode(lookup.get()) == InstagramMedia.shortcode(link))
            if (sessionTest) {
                val post = DownloadRouter.lookupInstagramPost(link)
                val source = post?.let(InstagramMedia::videoFormats)?.minByOrNull { it.height ?: Int.MAX_VALUE }
                    ?: com.downloadforge.app.extractor.MediaExtractor.probe(link)?.options
                        ?.mapNotNull { it.direct }?.firstOrNull { it.hasVideo }
                val reason = com.downloadforge.app.extractor.MediaExtractor.lastError.orEmpty()
                val category = when {
                    source != null -> "available"
                    Regex("login|log in|cookies|401", RegexOption.IGNORE_CASE).containsMatchIn(reason) -> "login"
                    Regex("network|timed out|DNS", RegexOption.IGNORE_CASE).containsMatchIn(reason) -> "network"
                    Regex("429|rate.limit", RegexOption.IGNORE_CASE).containsMatchIn(reason) -> "limit"
                    else -> "unknown"
                }
                report("format=${source != null} result=$category")
                assertNotNull("No downloadable public Reel format", source)
                verifyFile(Request(source!!.url, "reel.mp4", ""), false, source.headersJson)
            }
            return
        }
        if (result.items.firstOrNull { it.kind == kind }?.silent == true) {
            rule.onNodeWithText("No audio", substring = true).assertIsDisplayed()
        }
        rule.onAllNodes(hasText(if (audio) "Audio" else "Video", substring = true) and hasClickAction())[0].performClick()
        rule.waitUntil(8000) { rule.onAllNodes(hasText("Download")).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithText("Download").performScrollTo().performClick()
        rule.waitUntil(5000) { file.get() != null }
        val request = file.get()
        assertTrue(result.items.any { it.kind == kind && it.url == request.url })
        if (result.postVideo) assertTrue(request.name.startsWith("Instagram_" + InstagramMedia.shortcode(link)))
        verifyFile(request, audio, expectedSilent = result.items.first { it.url == request.url }.silent)
    }

    private fun verifyFile(request: Request, audio: Boolean, suppliedHeaders: String? = null, expectedSilent: Boolean = false) {
        val root = File(context.cacheDir, "public-media-" + UUID.randomUUID())
        check(root.mkdir())
        val engine = AndroidDownloadEngine(root.absolutePath)
        try {
            val headers = suppliedHeaders ?: request.ua.takeIf { it.isNotBlank() }?.let {
                org.json.JSONObject().put("User-Agent", it).toString()
            }
            val id = engine.addDownloadWithHeaders(request.url, request.name, root.absolutePath, 2u, true, headers)
            engine.startDownload(id)
            rule.waitUntil(90000) { engine.getJobProgress(id)?.status in setOf("complete", "error") }
            val state = requireNotNull(engine.getJobProgress(id))
            assertEquals("complete", state.status)
            val media = MediaExtractor()
            try {
                val output = File(requireNotNull(state.finalPath))
                media.setDataSource(output.absolutePath)
                val tracks = (0 until media.trackCount).map { media.getTrackFormat(it).getString(MediaFormat.KEY_MIME).orEmpty() }
                val hasVideo = tracks.any { it.startsWith("video/") }
                val hasAudio = tracks.any { it.startsWith("audio/") }
                report("bytes=${output.length()} video=$hasVideo audio=$hasAudio")
                assertTrue(if (audio) hasAudio else hasVideo)
                if (expectedSilent) assertFalse(hasAudio)
            } finally {
                media.release()
            }
        } finally {
            engine.close()
            root.deleteRecursively()
        }
    }
}
