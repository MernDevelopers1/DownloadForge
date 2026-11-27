package com.downloadforge.app.ui

import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.Selection
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

class SelectionTest {
    private val mb = 1024L * 1024L

    private fun job(id: String, status: String, done: Long = 0, total: Long = 0) =
        AndroidJobSummary(id, "https://files.example.com/$id", "$id.zip", "/storage/emulated/0/Download/DownloadForge", null,
            total.toULong(), done.toULong(), status, "Compressed", if (status == "error") "NETWORK" else null,
            if (status == "error") "no connection" else null, false)

    private val rows = DownloadRows.build(
        listOf(
            job("run", "downloading", 5 * mb, 10 * mb),
            job("queued", "queued", 0, 10 * mb),
            job("paused", "paused", 3 * mb, 10 * mb),
            job("done", "complete", 10 * mb, 10 * mb),
            job("failed", "error", 1 * mb, 10 * mb),
            // A running yt-dlp video: it can be stopped, not paused.
            job("ytdlp-run:1234", "downloading", 1 * mb, 10 * mb),
        ),
        mapOf("run" to AndroidJobProgress("run", "downloading", (10 * mb).toULong(), (5 * mb).toULong(), mb.toULong(), 50.0, "x", null, null, null, emptyList())),
    )

    private fun ids(list: List<com.downloadforge.app.ui.model.DownloadRow>) = list.map { it.id }.toSet()

    @Test
    fun startTakesPausedQueuedAndFailedPauseTakesRunningEngineJobs() {
        val t = Selection.targets(rows, rows.map { it.id }.toSet())
        assertEquals(setOf("queued", "paused", "failed"), ids(t.start))
        assertEquals(setOf("run"), ids(t.pause))
        assertEquals(rows.map { it.id }.toSet(), ids(t.delete))
    }

    @Test
    fun onlyTheSelectedRowsCountAndGoneRowsDropOut() {
        val t = Selection.targets(rows, setOf("done", "paused", "deleted-meanwhile"))
        assertEquals(setOf("paused"), ids(t.start))
        assertEquals(emptySet<String>(), ids(t.pause))
        assertEquals(setOf("done", "paused"), ids(t.delete))
    }

    @Test
    fun toggleAddsAndRemoves() {
        assertEquals(setOf("a"), Selection.toggle(emptySet(), "a"))
        assertEquals(setOf("b"), Selection.toggle(setOf("a", "b"), "a"))
    }

    @Test
    fun selectAllPicksTheShownRowsThenClearsThem() {
        val shown = rows.take(2)
        val all = Selection.toggleAll(setOf("done"), shown)
        assertEquals(setOf("done", "run", "queued"), all)
        // Everything shown is picked already: Select all clears them, other picks stay.
        assertEquals(setOf("done"), Selection.toggleAll(all, shown))
        assertEquals(emptySet<String>(), Selection.toggleAll(emptySet(), emptyList()))
    }
}
