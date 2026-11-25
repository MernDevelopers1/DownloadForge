package com.downloadforge.app.service

import com.downloadforge.app.ui.model.Units
import uniffi.download_jni.AndroidJobProgress
import kotlin.math.floor

/** The ongoing notification's content (board "MobNotification"), as plain data. */
data class ProgressSummary(
    val count: Int,
    val speedBytes: Long,
    val jobId: String,
    val name: String,
    val percent: Int,
    val indeterminate: Boolean,
    val sizeText: String,
) {
    val speedText: String get() = Units.speed(speedBytes)
}

object NotificationModel {
    /** All running downloads: the summed speed, and the fastest one by name and percentage. */
    fun progress(jobs: Collection<AndroidJobProgress>): ProgressSummary? {
        if (jobs.isEmpty()) return null
        val shown = jobs.sortedWith(compareByDescending<AndroidJobProgress> { it.speedBytesPerSec }.thenBy { it.jobId }).first()
        val total = shown.totalBytes.toLong()
        return ProgressSummary(
            count = jobs.size,
            speedBytes = jobs.sumOf { it.speedBytesPerSec.toLong() },
            jobId = shown.jobId,
            name = shown.filename,
            percent = if (total > 0) floor(shown.downloadedBytes.toDouble() * 100 / total).toInt().coerceIn(0, 100) else 0,
            indeterminate = total <= 0,
            sizeText = Units.pair(shown.downloadedBytes.toLong(), total),
        )
    }

    /** One "complete" / "failed" notification per job, well away from 1001 and 9001. */
    fun finishedId(jobId: String): Int = 20_000 + (jobId.hashCode() and 0x3FFF_FFFF)
}
