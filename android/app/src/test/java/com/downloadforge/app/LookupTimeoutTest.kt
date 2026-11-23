package com.downloadforge.app

import com.downloadforge.app.extractor.LookupTimeout
import com.downloadforge.app.extractor.RoutingRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class LookupTimeoutTest {
    @Test
    fun aLookupThatNeverAnswersIsKilledAndReportedAsATimeout() {
        val released = CountDownLatch(1)
        var killedId: String? = null
        var ranId: String? = null
        val started = System.nanoTime()
        try {
            LookupTimeout.run(200, kill = { id -> killedId = id; released.countDown() }) { id ->
                ranId = id
                // Stands in for YoutubeDL.execute on a server that never answers: only the kill ends it.
                if (!released.await(30, TimeUnit.SECONDS)) error("never killed")
                throw RuntimeException("process destroyed")
            }
            fail("a lookup past its limit must throw")
        } catch (e: LookupTimeout.TimedOut) {
            assertTrue("the user sees the network message", RoutingRules.isNetworkError(e.message))
        }
        val elapsedMs = (System.nanoTime() - started) / 1_000_000
        assertTrue("ended near the limit, took $elapsedMs ms", elapsedMs < 10_000)
        assertEquals("the killed process is the one that ran", ranId, killedId)
    }

    @Test
    fun aLookupThatAnswersInTimeKeepsItsResultAndIsNotKilled() {
        var killed = false
        val out = LookupTimeout.run(5_000, kill = { killed = true }) { "{\"title\":\"x\"}" }
        assertEquals("{\"title\":\"x\"}", out)
        Thread.sleep(50)
        assertFalse(killed)
    }

    @Test
    fun anErrorBeforeTheLimitIsTheLookupsOwnError() {
        try {
            LookupTimeout.run(5_000, kill = {}) { throw IllegalStateException("ERROR: Unsupported URL") }
            fail("the error must reach the caller")
        } catch (e: IllegalStateException) {
            assertEquals("ERROR: Unsupported URL", e.message)
        }
    }
}
