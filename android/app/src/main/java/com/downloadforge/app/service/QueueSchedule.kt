package com.downloadforge.app.service

import androidx.work.NetworkType
import java.time.DayOfWeek
import java.time.LocalDateTime

/**
 * The queue's scheduled start (board "MobQueues"): a time of day, the days it repeats on (none =
 * once), and the WorkManager constraints "only while charging" and "Wi-Fi only".
 */
data class QueueSchedule(
    val enabled: Boolean = false,
    val hour: Int = 2,
    val minute: Int = 0,
    val days: Set<DayOfWeek> = emptySet(),
    val whileCharging: Boolean = false,
    val wifiOnly: Boolean = false,
) {
    val repeats: Boolean get() = days.isNotEmpty()

    val networkType: NetworkType get() = if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED

    /** The first start strictly after [now]. */
    fun nextRun(now: LocalDateTime): LocalDateTime {
        val today = now.toLocalDate().atTime(hour, minute)
        for (offset in 0L..7L) {
            val candidate = today.plusDays(offset)
            if (!candidate.isAfter(now)) continue
            if (days.isEmpty() || candidate.dayOfWeek in days) return candidate
        }
        return today.plusDays(7)
    }
}
