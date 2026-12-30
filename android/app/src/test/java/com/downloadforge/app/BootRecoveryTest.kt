package com.downloadforge.app

import com.downloadforge.app.service.eligibleJob
import org.junit.Assert.*
import org.junit.Test

class BootRecoveryTest {
    @Test fun recoveryOnlyTakesInterruptedFiles() {
        val interrupted = setOf("file")
        assertTrue(eligibleJob("file", "paused", interrupted))
        assertFalse(eligibleJob("user", "paused", interrupted))
        assertFalse(eligibleJob("file", "paused", emptySet()))
        for (status in listOf("complete", "error", "queued", "downloading", "stopped")) {
            assertFalse(eligibleJob("file", status, interrupted))
        }
    }

    @Test fun ordinarySchedulesStillTakeQueuedAndPausedJobs() {
        assertTrue(eligibleJob("file", "queued", null))
        assertTrue(eligibleJob("file", "paused", null))
        assertFalse(eligibleJob("file", "complete", null))
    }
}
