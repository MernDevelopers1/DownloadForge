package com.downloadforge.app.ui

import android.media.MediaExtractor
import android.media.MediaFormat
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.downloadforge.app.extractor.DownloadRouter
import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.extractor.QualityOptions
import androidx.work.WorkInfo
import androidx.work.WorkManager
import com.downloadforge.app.extractor.Probe
import com.downloadforge.app.service.YtDlpDownloadWorker
import com.downloadforge.app.ui.screens.BrowserScreen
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
class VideoSiteTest {
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()
    private val instrument = InstrumentationRegistry.getInstrumentation()
    private val context = instrument.targetContext

    private fun report(message: String) {
        instrument.sendStatus(0, Bundle().apply { putString("mediaQA", message) })
    }

    @Test fun tiktokOther() = exercise("https://www.tiktok.com/@nasa/video/7706264639297850637")
    @Test fun youtubeSmall() = exercise("https://www.youtube.com/watch?v=jNQXAC9IVRw")
    @Test fun youtube() = exercise("https://www.youtube.com/watch?v=HOfdboHvshg")
    @Test fun facebook() = exercise("https://www.facebook.com/cnn/videos/10155529876156509/")
    @Test fun tiktok() = exercise("https://www.tiktok.com/@nasa/video/7665075736742530317")
    @Test fun xVideo() = exercise("https://x.com/SpaceX/status/1845442658397049011")

    private fun exercise(link: String) {
        assumeTrue(InstrumentationRegistry.getArguments().getString("publicNetwork") == "true")
        assumeTrue(context.packageName == "com.downloadforge.app.debug.publicqa")
        val loaded = AtomicReference<String>()
        val lookup = AtomicReference<String>()
        val prompt = androidx.compose.runtime.mutableStateOf<DownloadViewModel.QualityPrompt?>(null)
        val picked = AtomicReference<QualityOptions.Option>()
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                BrowserScreen(Modifier, link, loaded::set, {}, lookup::set) { _, _, _, _ -> error("Unrequested file") }
                prompt.value?.let { QualityDialog(it, { option ->
                    picked.set(option)
                    prompt.value = null
                }, { prompt.value = null }) }
            }
        }
        rule.waitUntil(35000) { loaded.get() != null }
        rule.mainClock.advanceTimeBy(3000)
        val expected = requireNotNull(BrowserLinks.videoPage(link))
        report("samePage=${BrowserLinks.videoPage(loaded.get()) == expected}")
        val tag = if (InstrumentationRegistry.getArguments().getString("inline") == "true") "player-download-0" else "media-download"
        rule.waitUntil(20000) { rule.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(tag).performClick()
        rule.waitUntil(8000) { lookup.get() != null }
        assertTrue("Expected the same video", expected == lookup.get())
        val root = File(context.cacheDir, "site-" + UUID.randomUUID())
        check(root.mkdir())
        try {
            val outcome = kotlinx.coroutines.runBlocking {
                DownloadRouter.route(context, lookup.get(), null, root.absolutePath, 2u, true, true)
            }
            val probe = (outcome as? DownloadRouter.Outcome.Choose)?.probe
            val error = com.downloadforge.app.extractor.MediaExtractor.lastError.orEmpty()
            val reason = listOf("400","404","403","401","429","login","sign in","cookies","unsupported","timeout","bot","unavailable","format","JavaScript","network","captcha","extract","No such file","empty","connection","denied","HTTP","SSL","not found","resolve","tweet","video","JSON","no data","data","guest","timeout","retry").filter { error.contains(it,true) }
            report("qualityPicker=${probe != null} reasons=$reason")
            val options = requireNotNull(probe).options
            val videos = options.filterNot { it.audioOnly }
            report("sizes=${videos.map { it.direct?.shortSide ?: it.mergeHeight }} audioOnly=${options.any { it.audioOnly }}")
            val maxSide = InstrumentationRegistry.getArguments().getString("maxSide")?.toIntOrNull() ?: 1080
            val selected = videos.first { (it.sizeBytes ?: 0L) < 80_000_000 && (it.direct?.shortSide ?: it.mergeHeight ?: 0) <= maxSide }
            report("requested=${selected.direct?.shortSide ?: selected.mergeHeight} direct=${selected.direct != null} player=${selected.direct?.id?.startsWith("tiktok") == true} hls=${selected.direct?.protocol?.contains("m3u8") == true}")
            val loadedProbe = requireNotNull(probe)
            fun pick(option: QualityOptions.Option) {
                picked.set(null)
                rule.runOnIdle { prompt.value = DownloadViewModel.QualityPrompt(loadedProbe, null, 2, true, true) }
                rule.onNode(hasScrollToIndexAction()).performScrollToIndex(options.indexOf(option))
                rule.onNodeWithContentDescription("Download " + option.label).performClick()
                rule.waitUntil(5000) { picked.get() != null }
                assertTrue(picked.get() == option)
                val f = option.direct
                report("audioOnly=${option.audioOnly} hls=${f?.protocol?.contains("m3u8") == true} playlist=${f != null && BrowserLinks.manifest(f.url)}")
                val output = download(root, loadedProbe, picked.get())
                verify(output, option)
            }
            if (InstrumentationRegistry.getArguments().getString("onlyAudio") != "true") pick(selected)
            if (InstrumentationRegistry.getArguments().getString("onlyAudio") == "true") assertTrue(options.any { it.audioOnly })
            if (InstrumentationRegistry.getArguments().getString("skipAudioOnly") != "true") {
                options.firstOrNull { it.audioOnly }?.let(::pick)
            }
        } finally {
            root.deleteRecursively()
        }
    }

    private fun download(root: File, probe: Probe, selected: QualityOptions.Option): File {
        val direct = selected.direct
        if (direct != null && !direct.isPlaylist) {
            val engine = AndroidDownloadEngine(root.absolutePath)
            try {
                val id = engine.addDownloadWithHeaders(direct.url, "site.${direct.ext}", root.absolutePath, 2u, true, direct.headersJson)
                engine.startDownload(id)
                rule.waitUntil(240000) { engine.getJobProgress(id)?.status in setOf("complete", "error") }
                val state = requireNotNull(engine.getJobProgress(id))
                report("engineComplete=${state.status == "complete"}")
                assertEquals("complete", state.status)
                return File(requireNotNull(state.finalPath))
            } finally {
                engine.close()
            }
        }
        // Exercise the production merge / audio path with a private destination.
        val work = WorkManager.getInstance(context)
        fun jobs() = work.getWorkInfosByTag(YtDlpDownloadWorker.TAG).get()
        val before = jobs().map { it.id }.toSet()
        val result = DownloadRouter.download(context, probe, selected, "clip", root.absolutePath, 2u, true, false)
        assertTrue(result is DownloadRouter.Outcome.YtDlp)
        var finished: WorkInfo? = null
        try {
            rule.waitUntil(300000) {
                finished = jobs().firstOrNull { it.id !in before && it.state.isFinished }
                finished != null
            }
            val info = requireNotNull(finished)
            report("worker=" + info.state)
            assertEquals(WorkInfo.State.SUCCEEDED, info.state)
            val file = File(requireNotNull(info.outputData.getString(YtDlpDownloadWorker.KEY_PATH)))
            assertEquals(root.canonicalFile, file.canonicalFile.parentFile)
            assertTrue(YtDlpDownloadWorker.history(context).contains(file.absolutePath))
            YtDlpDownloadWorker.removeHistory(context, file.absolutePath)
            return file
        } finally {
            jobs().filter { it.id !in before && !it.state.isFinished }.forEach { work.cancelWorkById(it.id) }
        }
    }

    private fun verify(output: File, selected: QualityOptions.Option) {
        val media = MediaExtractor()
        try {
            val head = ByteArray(8)
            output.inputStream().use { it.read(head) }
            report("bytes=${output.length()} playlist=${String(head).startsWith("#EXTM3U")} mp4=${String(head).endsWith("ftyp")}")
            media.setDataSource(output.absolutePath)
            val tracks = (0 until media.trackCount).map { media.getTrackFormat(it) }
            val video = tracks.indexOfFirst { it.getString(MediaFormat.KEY_MIME)?.startsWith("video/") == true }
            val audio = tracks.indexOfFirst { it.getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true }
            report("bytes=${output.length()} video=${video >= 0} audio=${audio >= 0}")
            if (selected.audioOnly) {
                assertTrue("Expected isolated audio", video < 0 && audio >= 0)
                media.selectTrack(audio)
                val buffer = java.nio.ByteBuffer.allocate(262144)
                val start = media.sampleTime
                var end: Long
                do {
                    buffer.clear()
                    assertTrue(media.readSampleData(buffer, 0) > 0)
                    end = media.sampleTime
                } while (media.advance())
                report("audioMs=" + (end - start) / 1000)
                assertTrue("Truncated audio", end - start > 1_000_000)
                return
            }
            assertTrue("Missing video or audio", video >= 0 && audio >= 0)
            val width = tracks[video].getInteger(MediaFormat.KEY_WIDTH)
            val height = tracks[video].getInteger(MediaFormat.KEY_HEIGHT)
            report("width=$width height=$height sampleRate=${tracks[audio].getInteger(MediaFormat.KEY_SAMPLE_RATE)}")
            selected.mergeHeight?.let { assertEquals(it, height) }
            selected.direct?.shortSide?.let { assertEquals(it, minOf(width, height)) }
            for (index in listOf(video, audio)) {
                media.selectTrack(index)
                media.seekTo(0, MediaExtractor.SEEK_TO_CLOSEST_SYNC)
                assertTrue(media.readSampleData(java.nio.ByteBuffer.allocate(4 * 1024 * 1024), 0) > 0)
                media.unselectTrack(index)
            }
        } finally {
            media.release()
        }
    }
}
