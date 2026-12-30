package com.downloadforge.app

import com.downloadforge.app.extractor.QualityOptions
import com.downloadforge.app.extractor.QualityOptions.Format
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class QualityOptionsTest {
    private fun f(
        id: String, w: Int?, h: Int?, v: String? = "avc1.64001F", a: String? = "mp4a.40.2", ext: String = "mp4",
        protocol: String = "https", size: Long? = null, tbr: Double? = null, note: String? = null, fps: Double? = null,
    ) = Format(id, "https://cdn.example.com/$id", ext, protocol, w, h, fps, note, v, a, size, tbr)

    @Test
    fun highResolutionChoicesKeepAudioAndExactPortraitHeight() {
        val tracks = listOf(
            f("a", null, null, v = "none", ext = "m4a", size = 100),
            f("hd", 1920, 1080, a = "none", size = 1000),
            f("qhd", 2560, 1440, a = "none", size = 2000),
            f("vertical4k", 2160, 3840, a = "none", size = 4000)
        )
        val choices = QualityOptions.build(tracks)
        assertEquals(listOf("2160p", "1440p", "1080p", "Audio only"), choices.map { it.label })
        assertEquals(listOf(3840, 1440, 1080), choices.take(3).map { it.mergeHeight })
        assertEquals(listOf(4100L, 2100L, 1100L), choices.take(3).map { it.sizeBytes })
        assertTrue(QualityOptions.build(tracks.drop(1)).isEmpty())
    }

    @Test
    fun youtubeShapeOneRowPerResolutionHdIsMergedLowIsDirect() {
        val formats = listOf(
            f("sb0", 48, 27, v = "none", a = "none", ext = "mhtml", protocol = "mhtml"),
            f("140", null, null, v = "none", a = "mp4a.40.2", ext = "m4a", size = 3_000_000, tbr = 129.0),
            f("251", null, null, v = "none", a = "opus", ext = "webm", size = 3_200_000, tbr = 135.0),
            f("18", 640, 360, size = 10_000_000, tbr = 500.0),
            f("136", 1280, 720, a = "none", size = 20_000_000, tbr = 1500.0),
            f("247", 1280, 720, v = "vp9", a = "none", ext = "webm", size = 18_000_000, tbr = 1400.0),
            f("137", 1920, 1080, a = "none", size = 40_000_000, tbr = 3000.0),
            f("399", 1920, 1080, v = "av01.0.08M.08", a = "none", size = 30_000_000, tbr = 2500.0),
        )
        val o = QualityOptions.build(formats)
        assertEquals(listOf("1080p", "720p", "360p", "Audio only"), o.map { it.label })
        assertEquals(1080, o[0].mergeHeight)
        assertNull(o[0].direct)
        assertEquals(43_000_000L, o[0].sizeBytes) // best video + the m4a audio
        assertEquals("18", o[2].direct!!.id)
        assertEquals("140", o[3].direct!!.id) // m4a preferred over opus
        assertTrue(o[3].audioOnly)
    }

    @Test
    fun audioWithoutAVcodecFieldIsStillAudio() {
        // The phone's yt-dlp leaves `vcodec` out for YouTube audio but says "audio only" (2026-11-13:
        // the popup showed a "MEDIUM · M4A" video row and no "Audio only").
        val audio = f("140", null, null, v = null, ext = "m4a", note = "medium", size = 3_000_000).copy(audioOnlyHint = true)
        val o = QualityOptions.build(listOf(f("18", 640, 360), audio))
        assertEquals(listOf("360p", "Audio only"), o.map { it.label })
        assertEquals("140", o[1].direct!!.id)
    }

    @Test
    fun aCodeclessM4aIsAudioAndAacIsPreferredForAudioOnly() {
        // YouTube format 773 on the phone: no codecs, no resolution, only `ext=m4a` (shown as "MEDIUM").
        val o = QualityOptions.build(listOf(
            f("18", 640, 360),
            f("773", null, null, v = null, a = null, ext = "m4a", note = "medium", tbr = 900.0),
            f("380", null, null, v = "none", a = "ac-3", ext = "m4a", tbr = 384.0).copy(audioOnlyHint = true),
            f("258", null, null, v = "none", a = "mp4a.40.2", ext = "m4a", tbr = 380.0).copy(audioOnlyHint = true),
        ))
        assertEquals(listOf("360p", "Audio only"), o.map { it.label })
        assertEquals("258", o[1].direct!!.id)
    }

    @Test
    fun verticalVideoIsNamedByItsShortSide() {
        // A 720×1280 reel is "720p"; the merge filter still uses its real height.
        val o = QualityOptions.build(listOf(
            f("dash-v", 720, 1280, a = "none", tbr = 2000.0),
            f("dash-a", null, null, v = "none", ext = "m4a"),
            f("prog", 480, 854, tbr = 900.0),
        ))
        assertEquals(listOf("720p", "480p", "Audio only"), o.map { it.label })
        assertEquals(1280, o[0].mergeHeight)
        assertEquals("prog", o[1].direct!!.id)
    }

    @Test
    fun tiktokShapePrefersH264WithoutWatermark() {
        val o = QualityOptions.build(listOf(
            f("download", 1080, 1920, note = "Download video, watermarked", tbr = 3000.0),
            f("bytevc1_1080p", 1080, 1920, v = "h265", tbr = 1800.0),
            f("h264_1080p", 1080, 1920, v = "h264", tbr = 2500.0),
            f("h264_540p", 576, 1024, v = "h264", tbr = 900.0),
        ))
        assertEquals(listOf("1080p", "576p"), o.map { it.label })
        assertEquals("h264_1080p", o[0].direct!!.id)
    }

    @Test
    fun aWatermarkedCopyWithoutHeightIsNotARow() {
        // TikTok on the phone, 2026-11-13: the popup showed a "WATERMARKED" row next to 1080p/720p.
        val o = QualityOptions.build(listOf(
            f("download", null, null, note = "watermarked"),
            f("h264_720p", 720, 1280, v = "h264"),
        ))
        assertEquals(listOf("720p"), o.map { it.label })
        // …but it is offered when it is the only video.
        assertEquals(listOf("WATERMARKED"), QualityOptions.build(listOf(f("download", null, null, note = "watermarked"))).map { it.label })
    }

    @Test
    fun facebookShapeWithoutHeightsUsesTheNote() {
        val o = QualityOptions.build(listOf(
            f("sd", null, null, note = "sd", tbr = 600.0),
            f("hd", null, null, note = "hd", tbr = 2000.0),
        ))
        assertEquals(listOf("HD", "SD"), o.map { it.label })
        assertEquals("hd", o[0].direct!!.id)
    }

    @Test
    fun audioPlaylistsAreAssembledInsteadOfSavedAsMediaFiles() {
        val hls = f("audio-128", null, null, v = "none", ext = "m4a", protocol = "m3u8_native")
        val row = QualityOptions.build(listOf(hls)).single()
        assertTrue(row.audioOnly)
        assertTrue(row.direct!!.isPlaylist)
        assertEquals("audio-128/ba[ext=m4a]/ba", QualityOptions.fallbackFormat(row))
        assertTrue(hls.copy(protocol = "https", url = "https://video.example/audio.m3u8?x=1").isPlaylist)
        assertTrue(!hls.copy(protocol = "https", url = "https://video.example/audio.m4a").isPlaylist)
    }

    @Test
    fun hlsKeepsItsFormatIdButRequiresTheStreamWorker() {
        val o = QualityOptions.build(listOf(
            f("hls-720", 1280, 720, protocol = "m3u8_native"),
            f("dash-480", 854, 480, protocol = "http_dash_segments"),
            f("silent-1080", 1920, 1080, a = "none"),
        ))
        // 1080 has no audio anywhere to merge with → no row; 480 only as DASH → yt-dlp merge row.
        assertEquals(listOf("720p", "480p"), o.map { it.label })
        assertEquals("hls-720", o[0].direct!!.id)
        assertTrue(o[0].direct!!.isPlaylist)
        assertNull(o[1].direct)
        assertEquals(480, o[1].mergeHeight)
    }

    @Test
    fun displayMatchesTheSelectedFileRatherThanAnUnusedVariant() {
        val options = QualityOptions.build(listOf(
            f("direct", 1280, 720, fps = 30.0),
            f("silent", 1280, 720, a = "none", fps = 60.0)
        ))
        assertEquals("720p", options.single().label)
        assertEquals("direct", options.single().direct?.id)
    }

    @Test
    fun xAudioUsesTheWorkerWhenOnlyAMuxedFileOrAPlaylistIsAvailable() {
        val video = f("mp4", 1280, 720)
        val audio = f("hls", null, null, v = "none", ext = "m4a", protocol = "m3u8_native")
        for (formats in listOf(listOf(video), listOf(video, audio))) {
            val option = QualityOptions.forPage("https://x.com/nasa/status/1234", formats).last()
            assertTrue(option.audioOnly)
            assertNull(option.direct)
            assertEquals(video, option.audioSource)
            assertEquals("clip.m4a", QualityOptions.fileName("clip", option))
        }
    }

    @Test
    fun highFrameRateIsShownAndSizesAreReadable() {
        val o = QualityOptions.build(listOf(f("299", 1920, 1080, fps = 60.0, size = 52_428_800)))
        assertEquals("1080p60", o[0].label)
        assertEquals("MP4 · 50.0 MB", o[0].detail)
        assertEquals("1.50 GB", QualityOptions.humanSize(1_610_612_736))
        assertEquals("1 KB", QualityOptions.humanSize(1))
    }

    // User report 2026-11-25: a playlist entry handed to the engine was saved as
    // "034 - Purani Jeans - Ali Haider _pakipop.com_" with no extension, so no app could open it.
    @Test
    fun aGivenNameGetsTheFormatsExtension() {
        val o = QualityOptions.build(listOf(f("18", 640, 360), f("140", null, null, v = "none", ext = "m4a")))
        assertEquals("034 - Purani Jeans - Ali Haider _pakipop.com_.m4a", QualityOptions.withExtension("034 - Purani Jeans - Ali Haider _pakipop.com_", o[1]))
        assertEquals("001 - Clip.mp4", QualityOptions.withExtension("001 - Clip", o[0]))
        assertEquals("song.M4A", QualityOptions.withExtension("song.M4A", o[1]))
        assertEquals("Clip [360p].mp4", QualityOptions.withExtension("Clip [360p].mp4", o[0]))
    }

    @Test
    fun fileNamesCarryTheQuality() {
        val o = QualityOptions.build(listOf(f("18", 640, 360), f("140", null, null, v = "none", ext = "m4a")))
        assertEquals("Clip [360p].mp4", QualityOptions.fileName("Clip", o[0]))
        assertEquals("Clip.m4a", QualityOptions.fileName("Clip", o[1]))
    }

    // Phase 12 review F-F: when the engine refuses a chosen single file (TikTok's CDN), yt-dlp
    // must download that same format, never the best one.
    @Test
    fun theFallbackAsksYtDlpForTheChosenFormatId() {
        val fb = QualityOptions.build(listOf(
            f("sd", null, null, note = "sd", size = 1_000_000, tbr = 500.0),
            f("hd", null, null, note = "hd", size = 3_000_000, tbr = 1500.0),
        ))
        val sd = fb.single { it.label == "SD" }
        // No height: only that id. A "/best" tail would turn an SD choice into HD.
        assertEquals("sd", QualityOptions.fallbackFormat(sd))

        val tt = QualityOptions.build(listOf(
            f("h264_540p_1-0", 576, 1024, size = 4_000_000),
            f("download_addr-0", 576, 1024, note = "watermarked", size = 5_000_000),
        ))
        assertEquals(
            "h264_540p_1-0/" + com.downloadforge.app.extractor.RoutingRules.preferredFormat(1024),
            QualityOptions.fallbackFormat(tt.first()),
        )

        val audio = QualityOptions.build(listOf(
            f("18", 640, 360), f("140", null, null, v = "none", ext = "m4a"),
        )).single { it.audioOnly }
        assertEquals("140/ba[ext=m4a]/ba", QualityOptions.fallbackFormat(audio))
    }

    @Test
    fun aFormatIdThatIsNotAPlainIdIsNotPutInTheSelector() {
        // yt-dlp selector syntax in an id would change what is selected: fall back to the height.
        val o = QualityOptions.build(listOf(f("a/b+c", 640, 360)))
        assertEquals(com.downloadforge.app.extractor.RoutingRules.preferredFormat(360), QualityOptions.fallbackFormat(o.first()))
        // ...and without a height there is nothing safe to ask for.
        val n = QualityOptions.build(listOf(f("x[y]", null, null, note = "hd")))
        assertNull(QualityOptions.fallbackFormat(n.first()))
    }

    @Test
    fun aMergedRowHasNoEngineFallbackFormat() {
        val o = QualityOptions.build(listOf(
            f("137", 1920, 1080, a = "none"), f("140", null, null, v = "none", ext = "m4a"),
        ))
        assertNull(o.first().direct)
        assertNull(QualityOptions.fallbackFormat(o.first())) // the merge path passes the height itself
    }

    @Test fun tiktokPrefersDirectAudioThenSmallCombinedMp4() {
        val url = "https://www.tiktok.com/@nasa/video/1234567890123456789"
        val small = f("small", 540, 960)
        val videos = listOf(f("large", 1080, 1920), small)
        assertEquals(small, QualityOptions.forPage(url, videos).last().audioSource)
        val audio = f("aac", null, null, v = "none", ext = "m4a")
        assertEquals(audio, QualityOptions.forPage(url, videos + audio).last().direct)
        assertTrue(QualityOptions.forPage(url, listOf(small.copy(acodec = "opus"))).none { it.audioOnly })
    }
}
