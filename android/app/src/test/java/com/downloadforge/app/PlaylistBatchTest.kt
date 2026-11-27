package com.downloadforge.app

import com.downloadforge.app.extractor.PlaylistBatch
import com.downloadforge.app.extractor.PlaylistOptions
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Review fixes (Phase 12F): link detection by host, and a batch that survives process death. */
class PlaylistBatchTest {

    @Test
    fun playlistLinksAreDetectedByHostNotBySubstring() {
        assertFalse(PlaylistOptions.isPlaylistUrl("https://files.example/get?checklist=1"))
        assertFalse(PlaylistOptions.isPlaylistUrl("https://files.example/get?id=3&list=all"))
        assertFalse(PlaylistOptions.isPlaylistUrl("https://www.youtube.com/shorts/abcd1234efg"))
        assertTrue(PlaylistOptions.isPlaylistUrl("https://youtu.be/abcd1234efg?list=PL1234567890"))
        assertTrue(PlaylistOptions.isPlaylistUrl("https://m.youtube.com/playlist?list=PL1234567890"))
        assertTrue(PlaylistOptions.isPlaylistUrl("https://www.youtube.com/@ChannelName/shorts"))
        assertTrue(PlaylistOptions.isVideoInPlaylistUrl("https://youtu.be/abcd1234efg?list=PL1234567890"))
        assertFalse(PlaylistOptions.isVideoInPlaylistUrl("https://www.youtube.com/playlist?list=PL1&dev=1"))
    }

    @Test
    fun thisVideoDropsOnlyThePlaylistParameters() {
        assertEquals(
            "https://www.youtube.com/watch?v=abcd1234efg&t=10",
            PlaylistOptions.withoutPlaylist("https://www.youtube.com/watch?v=abcd1234efg&list=PL1&index=2&t=10")
        )
        assertEquals("https://youtu.be/abcd1234efg", PlaylistOptions.withoutPlaylist("https://youtu.be/abcd1234efg?list=PL1"))
        assertFalse(PlaylistOptions.isPlaylistUrl(PlaylistOptions.withoutPlaylist("https://youtu.be/abcd1234efg?list=PL1")))
    }

    private fun batch() = PlaylistBatch(
        title = "Mix", directory = "/sdcard/Download/DownloadForge/Mix", rule = "720p",
        connections = 4, publicOnly = true, startNow = true,
        items = listOf(
            PlaylistBatch.Item("https://www.youtube.com/watch?v=a", "001 - A\tB", null),
            PlaylistBatch.Item("https://www.youtube.com/watch?v=b", "002 - Private", "private"),
            PlaylistBatch.Item("https://www.youtube.com/watch?v=c", "003 - C", null),
        )
    )

    @Test
    fun batchRoundTripsThroughItsFile() {
        val b = batch()
        val back = PlaylistBatch.decode(b.encode())
        assertEquals(b.copy(items = b.items.map { it.copy(name = it.name.replace('\t', ' ')) }), back)
    }

    @Test
    fun batchResumesAfterAKillWithoutRedoingFinishedEntries() {
        val b = batch()
        var cursor = 0
        var saved = PlaylistBatch.Summary(0, 0)
        val processed = mutableListOf<String>()
        // First run: the process dies while entry 3 is being handed over.
        try {
            PlaylistBatch.run(b, cursor, process = { item ->
                if (item.url.endsWith("=c")) throw IllegalStateException("killed")
                processed += item.url; true
            }, save = { next, s -> cursor = next; saved = s })
        } catch (e: IllegalStateException) {
        }
        assertEquals(2, cursor)
        // Restart from the saved cursor: only entry 3 runs.
        val summary = PlaylistBatch.run(b, cursor, done = saved, process = { item -> processed += item.url; true }, save = { next, s -> cursor = next; saved = s })
        assertEquals(listOf("https://www.youtube.com/watch?v=a", "https://www.youtube.com/watch?v=c"), processed)
        assertEquals(3, cursor)
        // The summary covers the whole batch, not only the entries after the restart.
        assertEquals(PlaylistBatch.Summary(2, 1), summary)
        assertEquals(summary, saved)
        // A full run counts the unavailable entry as skipped and never hands it over.
        val seen = mutableListOf<String>()
        val full = PlaylistBatch.run(b, 0, process = { seen += it.url; it.url.endsWith("=a") }, save = { _, _ -> })
        assertEquals(listOf("https://www.youtube.com/watch?v=a", "https://www.youtube.com/watch?v=c"), seen)
        assertEquals(1, full.downloaded)
        assertEquals(2, full.skipped)
    }

    // A pending entry the user cancelled from the list is skipped, never handed over.
    @Test
    fun cancelledEntriesAreSkipped() {
        val seen = mutableListOf<String>()
        val summary = PlaylistBatch.run(batch(), 0, process = { seen += it.url; true }, save = { _, _ -> }, cancelled = { it == 2 })
        assertEquals(listOf("https://www.youtube.com/watch?v=a"), seen)
        assertEquals(PlaylistBatch.Summary(1, 2), summary)
    }
}
