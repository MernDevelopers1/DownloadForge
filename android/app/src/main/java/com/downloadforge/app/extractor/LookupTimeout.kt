package com.downloadforge.app.extractor

import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A yt-dlp lookup (formats or a playlist listing) must end even when the server accepts the
 * connection and never answers: otherwise "Add" spins forever (Phase 12F-b review, gnu.org).
 * `--socket-timeout` bounds each read; [run] bounds the whole lookup and kills the process.
 */
object LookupTimeout {
    /** yt-dlp's per-read limit, in seconds. */
    const val SOCKET_TIMEOUT_S = 15

    /** One link's format list (Instagram takes ~25 s on a slow network). */
    const val PROBE_LIMIT_MS = 60_000L

    /** A playlist listing pages through up to 5,000 entries. */
    const val PLAYLIST_LIMIT_MS = 180_000L

    /** Thrown when the lookup ran past its limit. The message matches [RoutingRules.isNetworkError]. */
    class TimedOut(limitMs: Long) :
        Exception("ERROR: the site did not answer within ${limitMs / 1000} s (timed out)")

    private val watchdog = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "df-lookup-timeout").apply { isDaemon = true }
    }

    /**
     * Runs [block] with a fresh process id. If it is still running after [limitMs], [kill] is
     * called with that id and [TimedOut] is thrown, whatever [block] returned or threw after it.
     */
    fun <T> run(limitMs: Long, kill: (String) -> Unit, block: (String) -> T): T {
        val id = "lookup-" + UUID.randomUUID()
        val timedOut = AtomicBoolean(false)
        val alarm = watchdog.schedule({
            timedOut.set(true)
            kill(id)
        }, limitMs, TimeUnit.MILLISECONDS)
        try {
            val result = block(id)
            if (timedOut.get()) throw TimedOut(limitMs)
            return result
        } catch (e: TimedOut) {
            throw e
        } catch (e: Exception) {
            if (timedOut.get()) throw TimedOut(limitMs)
            throw e
        } finally {
            alarm.cancel(false)
        }
    }
}
