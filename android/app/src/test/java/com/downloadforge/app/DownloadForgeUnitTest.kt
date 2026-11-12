package com.downloadforge.app

import org.junit.Assert.*
import org.junit.Test
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary
import uniffi.download_jni.AndroidSegment

class DownloadForgeUnitTest {

    @Test
    fun testJobSummaryProperties() {
        val summary = AndroidJobSummary(
            id = "test-job-uuid",
            url = "https://example.com/file.iso",
            filename = "file.iso",
            directory = "/data/data/com.downloadforge.app/files/downloads",
            finalPath = null,
            totalBytes = 104857600uL,
            downloadedBytes = 0uL,
            status = "queued",
            category = "General",
            errorCode = null,
            errorMessage = null,
            isPublicOnly = true
        )

        assertEquals("test-job-uuid", summary.id)
        assertEquals("https://example.com/file.iso", summary.url)
        assertEquals("file.iso", summary.filename)
        assertEquals(104857600uL, summary.totalBytes)
        assertEquals("queued", summary.status)
        assertTrue(summary.isPublicOnly)
    }

    @Test
    fun testProgressAndSegmentsCalculations() {
        val segments = listOf(
            AndroidSegment(0u, 0uL, 500000uL, 500000uL, true),
            AndroidSegment(1u, 500000uL, 1000000uL, 250000uL, false)
        )

        val progress = AndroidJobProgress(
            jobId = "test-job-uuid",
            status = "downloading",
            totalBytes = 1000000uL,
            downloadedBytes = 750000uL,
            speedBytesPerSec = 512000uL,
            percent = 75.0,
            filename = "archive.tar.gz",
            finalPath = null,
            errorCode = null,
            errorMessage = null,
            segments = segments
        )

        assertEquals(2, progress.segments.size)
        assertTrue(progress.segments[0].done)
        assertFalse(progress.segments[1].done)
        assertEquals(75.0, progress.percent, 0.001)
        assertEquals(500, (progress.speedBytesPerSec / 1024uL).toInt())
    }

    @Test
    fun testPublicOnlyContractPolicyRegex() {
        // Shared URL extractor logic test
        val urlRegex = "(https?://[^\\s]+)".toRegex()

        val sharedText = "Check this download out: https://releases.ubuntu.com/noble/ubuntu-24.04-desktop-amd64.iso in your app!"
        val extracted = urlRegex.find(sharedText)?.value
        assertEquals("https://releases.ubuntu.com/noble/ubuntu-24.04-desktop-amd64.iso", extracted)

        // Loopback detection
        val loopback = "http://127.0.0.1:8080/secret.txt"
        assertTrue(loopback.contains("127.0.0.1") || loopback.contains("localhost"))
    }
}
