package com.downloadforge.app

import com.downloadforge.app.extractor.PlaylistOptions
import com.downloadforge.app.extractor.QualityOptions
import com.downloadforge.app.extractor.QualityOptions.Format
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaylistOptionsTest {

    @Test
    fun rangeStringParser() {
        assertTrue(PlaylistOptions.parseRangeString("", 10).isEmpty())
        assertTrue(PlaylistOptions.parseRangeString("   ", 10).isEmpty())
        assertEquals(setOf(1, 2, 3, 4, 5), PlaylistOptions.parseRangeString("1-5", 10))
        assertEquals(setOf(1, 2, 3, 4, 5, 8, 11, 12), PlaylistOptions.parseRangeString("1-5, 8, 11-13", 12))
        assertTrue(PlaylistOptions.parseRangeString("invalid, -2, 0, 99-100", 10).isEmpty())
        assertEquals(setOf(1, 2, 3, 4, 5), PlaylistOptions.parseRangeString("1-3, 2-4, 5", 10))
    }

    @Test
    fun numberingFormatting() {
        assertEquals("001 - Song", PlaylistOptions.formatPlaylistFilename(1, 15, "Song"))
        assertEquals("025 - Track", PlaylistOptions.formatPlaylistFilename(25, 150, "Track"))
        assertEquals("0005 - Clip", PlaylistOptions.formatPlaylistFilename(5, 1200, "Clip"))
    }

    @Test
    fun playlistUrlDetection() {
        assertTrue(PlaylistOptions.isPlaylistUrl("https://www.youtube.com/playlist?list=PL1234567890"))
        assertTrue(PlaylistOptions.isPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg&list=PL1234567890"))
        assertTrue(PlaylistOptions.isPlaylistUrl("https://youtube.com/@ChannelName/videos"))
        assertFalse(PlaylistOptions.isPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg"))
        assertFalse(PlaylistOptions.isPlaylistUrl("https://example.com/file.zip"))

        assertTrue(PlaylistOptions.isVideoInPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg&list=PL1234567890"))
        assertFalse(PlaylistOptions.isVideoInPlaylistUrl("https://www.youtube.com/playlist?list=PL1234567890"))
        assertFalse(PlaylistOptions.isVideoInPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg"))
    }

    private fun f(id: String, h: Int) = Format(
        id = id,
        url = "https://cdn.example.com/$id",
        ext = "mp4",
        protocol = "https",
        width = (h * 16) / 9,
        height = h,
        fps = 30.0,
        note = null,
        vcodec = "avc1",
        acodec = "mp4a",
        sizeBytes = 10_000_000L,
        tbr = 1000.0,
    )

    @Test
    fun qualityRuleSelectionAcceptanceTest() {
        // P12F-1 accept rule test:
        // "720p" on entries offering {1080, 720, 480}, {480, 360} and {1080 only}
        // gives 720, 480 and "Skipped: no format <= 720p" (null)

        val entry1Options = QualityOptions.build(listOf(f("1080", 1080), f("720", 720), f("480", 480)))
        val entry2Options = QualityOptions.build(listOf(f("480", 480), f("360", 360)))
        val entry3Options = QualityOptions.build(listOf(f("1080", 1080)))

        val sel1 = PlaylistOptions.selectQualityOption("720p", entry1Options)
        assertNotNull(sel1)
        assertEquals("720p", sel1!!.label)

        val sel2 = PlaylistOptions.selectQualityOption("720p", entry2Options)
        assertNotNull(sel2)
        assertEquals("480p", sel2!!.label)

        val sel3 = PlaylistOptions.selectQualityOption("720p", entry3Options)
        assertNull(sel3) // Skipped: no format <= 720p
    }

    @Test
    fun qualityRuleAudioSelection() {
        val audioFormat = Format(
            id = "140",
            url = "https://cdn.example.com/140",
            ext = "m4a",
            protocol = "https",
            width = null,
            height = null,
            fps = null,
            note = null,
            vcodec = "none",
            acodec = "mp4a.40.2",
            sizeBytes = 3_000_000L,
            tbr = 128.0,
            audioOnlyHint = true,
        )
        val options = QualityOptions.build(listOf(f("720", 720), audioFormat))
        val selAudio = PlaylistOptions.selectQualityOption("Audio only", options)
        assertNotNull(selAudio)
        assertTrue(selAudio!!.audioOnly)
        assertEquals("140", selAudio.direct!!.id)
    }
}
