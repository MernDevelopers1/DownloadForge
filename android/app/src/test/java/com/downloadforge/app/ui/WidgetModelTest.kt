package com.downloadforge.app.ui

import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.widget.WidgetModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

/** Board "MobWidget": the speed, the active count and up to three unfinished downloads. */
class WidgetModelTest {
    private val mb = 1024L * 1024L
    private fun job(id: String, status: String, done: Long, total: Long) = AndroidJobSummary(
        id, "https://x.example/$id", "$id.bin", "/d", null, total.toULong(), done.toULong(), status, "General", null, null, false
    )
    private fun live(id: String, done: Long, total: Long, speed: Long) = AndroidJobProgress(
        id, "downloading", total.toULong(), done.toULong(), speed.toULong(), done * 100.0 / total, "$id.bin", null, null, null, emptyList()
    )

    @Test
    fun runningDownloadsComeFirstThenWaitingOnesAtMostThree() {
        val rows = DownloadRows.build(
            listOf(job("q", "queued", 0, 10 * mb), job("done", "complete", 5 * mb, 5 * mb), job("a", "downloading", 0, 0),
                job("p", "paused", 3 * mb, 10 * mb), job("b", "downloading", 0, 0), job("e", "error", 1, 2)),
            mapOf("a" to live("a", 62 * mb, 100 * mb, 12 * mb), "b" to live("b", 31 * mb, 100 * mb, 3 * mb))
        )
        val w = WidgetModel.build(rows)
        assertEquals(listOf("a.bin", "b.bin", "q.bin"), w.rows.map { it.name })
        assertEquals(listOf(62, 31, 0), w.rows.map { it.percent })
        assertEquals("15 MB/s", w.speedText)
        assertEquals(2, w.active)
    }

    @Test
    fun nothingUnfinishedLeavesTheRowsEmpty() {
        val w = WidgetModel.build(DownloadRows.build(listOf(job("done", "complete", 1, 1)), emptyMap()))
        assertTrue(w.rows.isEmpty()); assertEquals(0, w.active); assertEquals("0 B/s", w.speedText)
    }
}
