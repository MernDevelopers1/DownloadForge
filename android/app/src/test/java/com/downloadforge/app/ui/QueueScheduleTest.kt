package com.downloadforge.app.ui

import androidx.work.NetworkType
import com.downloadforge.app.FakePrefs
import com.downloadforge.app.service.QueueSchedule
import com.downloadforge.app.storage.AppSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDateTime

/** Board "MobQueues": start the queue at a time, on chosen days, while charging, on Wi-Fi. */
class QueueScheduleTest {
    private val monday0100 = LocalDateTime.of(2026, 11, 23, 1, 0) // a Monday

    @Test
    fun withoutDaysItRunsOnceAtTheNextOccurrence() {
        val s = QueueSchedule(enabled = true, hour = 2, minute = 0)
        assertEquals(LocalDateTime.of(2026, 11, 23, 2, 0), s.nextRun(monday0100))
        assertEquals(LocalDateTime.of(2026, 11, 24, 2, 0), s.nextRun(monday0100.withHour(3)))
        // Exactly at the start time: the next one, never "now" twice.
        assertEquals(LocalDateTime.of(2026, 11, 24, 2, 0), s.nextRun(monday0100.withHour(2)))
        assertFalse(s.repeats)
    }

    @Test
    fun chosenDaysPickTheFirstMatchingDay() {
        val weekend = QueueSchedule(enabled = true, hour = 2, minute = 30, days = setOf(DayOfWeek.SATURDAY, DayOfWeek.SUNDAY))
        assertEquals(LocalDateTime.of(2026, 11, 28, 2, 30), weekend.nextRun(monday0100))
        val monday = QueueSchedule(enabled = true, hour = 2, minute = 0, days = setOf(DayOfWeek.MONDAY))
        assertEquals(LocalDateTime.of(2026, 11, 23, 2, 0), monday.nextRun(monday0100))
        assertEquals(LocalDateTime.of(2026, 11, 30, 2, 0), monday.nextRun(monday0100.withHour(2)))
        assertTrue(monday.repeats)
    }

    @Test
    fun wifiOnlyAsksForAnUnmeteredNetwork() {
        assertEquals(NetworkType.CONNECTED, QueueSchedule().networkType)
        assertEquals(NetworkType.UNMETERED, QueueSchedule(wifiOnly = true).networkType)
    }

    @Test
    fun theScheduleSurvivesARestart() {
        val prefs = FakePrefs()
        val s = QueueSchedule(true, 6, 45, setOf(DayOfWeek.MONDAY, DayOfWeek.FRIDAY), whileCharging = true, wifiOnly = true)
        AppSettings(prefs).setSchedule(s)
        assertEquals(s, AppSettings(prefs).schedule.value)
        assertEquals(QueueSchedule(), AppSettings(FakePrefs()).schedule.value)
    }
}
