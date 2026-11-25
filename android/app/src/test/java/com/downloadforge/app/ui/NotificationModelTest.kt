package com.downloadforge.app.ui

import com.downloadforge.app.service.DownloadForegroundService
import com.downloadforge.app.service.DownloadScheduleWorker
import com.downloadforge.app.service.NotificationModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.download_jni.AndroidJobProgress

/** Board "MobNotification": what the ongoing notification shows for the running downloads. */
class NotificationModelTest {
    private val mb = 1024L * 1024L
    private fun p(id: String, name: String, done: Long, total: Long, speed: Long) = AndroidJobProgress(
        id, "downloading", total.toULong(), done.toULong(), speed.toULong(), if (total > 0) done * 100.0 / total else 0.0,
        name, null, null, null, emptyList()
    )

    @Test
    fun theFastestDownloadIsShownAndSpeedsAreSummed() {
        val s = NotificationModel.progress(listOf(
            p("a", "slow.zip", 10 * mb, 100 * mb, 1 * mb),
            p("b", "Timber Hut Build.mp4", 62 * mb, 100 * mb, 12 * mb),
            p("c", "ubuntu.iso", 0, 0, 2 * mb),
        ))!!
        assertEquals(3, s.count)
        assertEquals(15 * mb, s.speedBytes)
        assertEquals("b", s.jobId); assertEquals("Timber Hut Build.mp4", s.name); assertEquals(62, s.percent)
        assertFalse(s.indeterminate)
        assertEquals("15 MB/s", s.speedText)
    }

    @Test
    fun anUnknownSizeIsIndeterminateAndNothingRunningIsNull() {
        val s = NotificationModel.progress(listOf(p("c", "stream.ts", 5 * mb, 0, 1)))!!
        assertTrue(s.indeterminate); assertEquals(0, s.percent)
        assertNull(NotificationModel.progress(emptyList()))
    }

    @Test
    fun finishedNotificationIdsNeverHitTheForegroundOnes() {
        assertEquals(1001, DownloadForegroundService.NOTIFICATION_ID)
        val ids = (0 until 5000).map { NotificationModel.finishedId("job-$it") }
        for (id in ids) {
            assertNotEquals(DownloadForegroundService.NOTIFICATION_ID, id)
            assertNotEquals(DownloadScheduleWorker.NOTIFICATION_ID, id)
        }
        assertEquals(NotificationModel.finishedId("same"), NotificationModel.finishedId("same"))
        assertEquals(5000, ids.toSet().size)
    }
}
