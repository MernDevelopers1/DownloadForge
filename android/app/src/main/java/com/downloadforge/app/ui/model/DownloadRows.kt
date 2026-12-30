package com.downloadforge.app.ui.model

import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary
import uniffi.download_jni.AndroidSegment
import java.util.Locale
import kotlin.math.floor
import kotlin.math.pow

/** The filter chips of board "MobDownloads". */
enum class Tab { ALL, ACTIVE, QUEUED, DONE }

/** What a row is doing, from the engine status (queued, probing, downloading, ...). */
enum class RowKind { RUNNING, QUEUED, PAUSED, DONE, FAILED }

/** The round button on a row. */
enum class RowAction { PAUSE, START, OPEN, RETRY, STOP }

/** One block of the 16-block mini segment bar: primary, secondary (the active edge) or border. */
enum class Block { DONE, ACTIVE, EMPTY }

/** One connection on the Detail board: how full its block is, from the bottom. */
data class Cell(val fill: Float, val done: Boolean)

data class DownloadRow(
    val id: String,
    val name: String,
    val ext: String,
    val host: String,
    val url: String,
    val directory: String,
    val finalPath: String?,
    val kind: RowKind,
    val action: RowAction,
    val fraction: Float,
    val percent: Int,
    val blocks: List<Block>,
    val downloadedBytes: Long,
    val totalBytes: Long,
    val speedBytes: Long,
    /** "255 / 412 MB" while unfinished, the total once done or queued ("2.1 GB"). */
    val sizeText: String,
    /** The running/paused line: "61% · 255 / 412 MB", "40%" (yt-dlp, size not known yet), "5 MB". */
    val progressText: String,
    val speedText: String,
    val timeLeft: String?,
    val error: String?,
    val segments: List<AndroidSegment>,
    /** A playlist entry not handed over yet: it waits its turn, no engine job or yt-dlp run exists. */
    val pending: Boolean = false,
) {
    /** The saved share of a failed download, or null when nothing was saved. */
    val savedPercent: Int? get() = percent.takeIf { it > 0 }
}

data class Totals(val speedBytes: Long, val active: Int, val queued: Int)

object DownloadRows {
    const val BLOCKS = 16
    private val running = setOf("probing", "downloading", "assembling")

    fun kindOf(status: String): RowKind = when (status) {
        in running -> RowKind.RUNNING
        "queued" -> RowKind.QUEUED
        "paused" -> RowKind.PAUSED
        "complete" -> RowKind.DONE
        else -> RowKind.FAILED
    }

    fun build(jobs: List<AndroidJobSummary>, progress: Map<String, AndroidJobProgress>): List<DownloadRow> =
        jobs.map { row(it, progress[it.id]) }

    fun row(job: AndroidJobSummary, live: AndroidJobProgress?): DownloadRow {
        val kind = kindOf(live?.status ?: job.status)
        val done = (live?.downloadedBytes ?: job.downloadedBytes).toLong()
        val total = (live?.totalBytes ?: job.totalBytes).toLong()
        val speed = if (kind == RowKind.RUNNING) (live?.speedBytesPerSec ?: 0uL).toLong() else 0L
        val fraction = when {
            kind == RowKind.DONE -> 1f
            total > 0 -> (done.toDouble() / total).toFloat().coerceIn(0f, 1f)
            // A yt-dlp run before yt-dlp printed the size: only its percentage is known.
            else -> ((live?.percent ?: 0.0) / 100.0).toFloat().coerceIn(0f, 1f)
        }
        val ytdlpRun = job.id.startsWith(YtDlpRuns.PREFIX)
        val pending = job.id.startsWith(PlaylistPending.PREFIX)
        val percent = floor(fraction * 100).toInt()
        val percentOnly = total <= 0 && fraction > 0f
        val sizeText = when {
            percentOnly -> "$percent%"
            kind == RowKind.DONE -> Units.size(if (total > 0) total else done)
            kind == RowKind.QUEUED -> if (total > 0) Units.size(total) else ""
            else -> Units.pair(done, total)
        }
        val progressText = when {
            percentOnly -> "$percent%"
            total > 0 -> "$percent% · " + Units.pair(done, total)
            else -> Units.size(done)
        }
        return DownloadRow(
            id = job.id,
            name = job.filename,
            ext = ext(job.filename),
            host = host(job.url),
            url = job.url,
            directory = job.directory,
            finalPath = job.finalPath?.ifBlank { null },
            kind = kind,
            action = if (ytdlpRun || pending) RowAction.STOP else when (kind) {
                RowKind.RUNNING -> RowAction.PAUSE
                RowKind.QUEUED, RowKind.PAUSED -> RowAction.START
                RowKind.DONE -> RowAction.OPEN
                RowKind.FAILED -> RowAction.RETRY
            },
            fraction = fraction,
            percent = percent,
            blocks = blocks(fraction, kind == RowKind.RUNNING),
            downloadedBytes = done,
            totalBytes = total,
            speedBytes = speed,
            sizeText = sizeText,
            progressText = progressText,
            // A yt-dlp run's speed comes from yt-dlp's own output (user report 2026-11-27); until it
            // prints one, the row says what is downloading it.
            speedText = if (ytdlpRun && speed <= 0) "yt-dlp" else Units.speed(speed),
            timeLeft = if (total > 0) Units.timeLeft(total - done, speed) else null,
            error = if (kind == RowKind.FAILED) cleanError(live?.errorMessage ?: job.errorMessage) else null,
            segments = live?.segments ?: emptyList(),
            pending = pending,
        )
    }

    /** Board "MobDownloads": the done share in primary, the next two blocks secondary while running. */
    fun blocks(fraction: Float, running: Boolean, n: Int = BLOCKS): List<Block> {
        val full = floor(fraction.coerceIn(0f, 1f) * n).toInt()
        return List(n) { k ->
            when {
                k < full -> Block.DONE
                running && k < full + 2 -> Block.ACTIVE
                else -> Block.EMPTY
            }
        }
    }

    /** Board "MobDetail": one block per connection, filled by its share of its range. */
    fun cells(segments: List<AndroidSegment>): List<Cell> = segments.map { s ->
        val len = s.end.toLong() - s.start.toLong()
        val fill = when {
            s.done -> 1f
            len > 0 -> (s.downloaded.toDouble() / len).toFloat().coerceIn(0f, 1f)
            else -> 0f
        }
        Cell(fill, s.done || fill >= 1f)
    }

    /**
     * The list order: unfinished and failed downloads on top (newest first: the engine lists by
     * creation, oldest first), then finished ones by [finishedAt] (the file's time), newest first.
     */
    fun newestFirst(
        engine: List<AndroidJobSummary>,
        extra: List<AndroidJobSummary>,
        finishedAt: (AndroidJobSummary) -> Long,
    ): List<AndroidJobSummary> {
        val all = engine.reversed() + extra
        val (done, open) = all.partition { it.status == "complete" }
        // Downloads in progress first (user request 2026-11-25), then failed, paused and queued.
        val rank = mapOf(RowKind.RUNNING to 0, RowKind.FAILED to 1, RowKind.PAUSED to 2, RowKind.QUEUED to 3)
        return open.sortedBy { rank[kindOf(it.status)] ?: 4 } + done.sortedByDescending(finishedAt)
    }

    fun filter(rows: List<DownloadRow>, tab: Tab, query: String = ""): List<DownloadRow> {
        val q = query.trim()
        return rows.filter { r ->
            val inTab = when (tab) {
                Tab.ALL -> true
                Tab.ACTIVE -> r.kind == RowKind.RUNNING || r.kind == RowKind.FAILED
                Tab.QUEUED -> r.kind == RowKind.QUEUED || r.kind == RowKind.PAUSED
                Tab.DONE -> r.kind == RowKind.DONE
            }
            inTab && (q.isEmpty() || r.name.contains(q, ignoreCase = true) || r.host.contains(q, ignoreCase = true))
        }
    }

    fun totals(rows: List<DownloadRow>) = Totals(
        speedBytes = rows.filter { it.kind == RowKind.RUNNING }.sumOf { it.speedBytes },
        active = rows.count { it.kind == RowKind.RUNNING },
        queued = rows.count { it.kind == RowKind.QUEUED || it.kind == RowKind.PAUSED },
    )

    /** The file-type badge: the extension in capitals (at most 4 letters), "FILE" without one. */
    fun ext(name: String): String {
        val e = name.substringAfterLast('.', "")
        return if (e.isEmpty() || e.length > 4 || e.contains(' ')) "FILE" else e.uppercase(Locale.ROOT)
    }

    /** An error for "Failed: <error>." without a doubled stop; null when there is nothing to say. */
    fun cleanError(e: String?): String? = e?.trim()?.trimEnd('.', ' ')?.ifBlank { null }

    /** The folder a finished file is in: null for the public Downloads tree (the UI says "Downloads"). */
    fun folderName(directory: String): String? {
        val parts = directory.trimEnd('/').split('/')
        if (parts.contains("Download")) return null
        return parts.lastOrNull()?.ifBlank { null }
    }

    /** The host without "www.", read by hand: stored links may hold spaces that java.net.URI refuses. */
    fun host(url: String): String {
        if (!url.contains("://")) return ""
        return url.substringAfter("://").substringBefore('/').substringBefore('?').substringBefore('#')
            .substringAfterLast('@').substringBefore(':').lowercase(Locale.ROOT).removePrefix("www.")
    }
}

/** Sizes and speeds as the boards write them: "86.4 MB", "1.8 / 5.9 GB", "12.4 MB/s". */
object Units {
    private val names = listOf("B", "KB", "MB", "GB", "TB")

    private fun unit(bytes: Long): Int {
        var i = 0
        var v = bytes.toDouble()
        while (v >= 1024 && i < names.lastIndex) { v /= 1024; i++ }
        return i
    }

    private fun number(bytes: Long, unit: Int): String {
        val v = bytes / 1024.0.pow(unit)
        val s = if (unit == 0 || v >= 100) String.format(Locale.ROOT, "%.0f", v) else String.format(Locale.ROOT, "%.1f", v)
        return s.removeSuffix(".0")
    }

    fun size(bytes: Long): String { val u = unit(bytes); return "${number(bytes, u)} ${names[u]}" }

    /** Done and total in the total's unit; the done size alone when the total is unknown. */
    fun pair(done: Long, total: Long): String {
        if (total <= 0) return size(done)
        val u = unit(total)
        return "${number(done, u)} / ${number(total, u)} ${names[u]}"
    }

    fun speed(bytesPerSec: Long): String = size(bytesPerSec) + "/s"

    /** "00:12" or "1:01:01"; null when nothing is moving. */
    fun timeLeft(remainingBytes: Long, bytesPerSec: Long): String? {
        if (bytesPerSec <= 0 || remainingBytes < 0) return null
        val s = remainingBytes / bytesPerSec
        val h = s / 3600; val m = (s % 3600) / 60; val sec = s % 60
        return if (h > 0) String.format(Locale.ROOT, "%d:%02d:%02d", h, m, sec)
        else String.format(Locale.ROOT, "%02d:%02d", m, sec)
    }
}

/** What the Add sheet and the share sheet show for a link before anything is downloaded. */
data class LinkPreview(val name: String, val ext: String, val host: String, val valid: Boolean) {
    companion object {
        private val schemes = setOf("http", "https", "ftp", "ftps")

        fun of(text: String): LinkPreview? {
            val s = text.trim()
            if (s.isEmpty()) return null
            if (s.startsWith("magnet:", true)) {
                val hash = com.downloadforge.app.extractor.PublicMagnet.hash(s)
                return LinkPreview(hash?.take(12) ?: "Invalid magnet link", "BT", "BitTorrent", hash != null)
            }
            val uri = try { java.net.URI(s) } catch (e: Exception) { null }
            val host = uri?.host?.removePrefix("www.").orEmpty()
            val valid = uri != null && uri.scheme?.lowercase() in schemes && host.isNotEmpty()
            val last = uri?.rawPath.orEmpty().trimEnd('/').substringAfterLast('/')
            val name = (try { java.net.URLDecoder.decode(last, "UTF-8") } catch (e: Exception) { last }).ifBlank { host.ifBlank { s } }
            return LinkPreview(name, DownloadRows.ext(name), host, valid)
        }
    }
}

/**
 * A yt-dlp download in WorkManager (video sites): it has no engine job, so it gets a row here.
 * [speedBytes] is yt-dlp's own speed; [waiting] means it waits for a free parallel-download slot.
 */
data class YtDlpRun(
    val workId: String,
    val url: String,
    val title: String?,
    val percent: Int,
    val speedBytes: Long = 0,
    val waiting: Boolean = false,
    /** The size yt-dlp printed for the stream it is downloading; 0 until it prints one. */
    val totalBytes: Long = 0,
)

object YtDlpRuns {
    const val PREFIX = "ytdlp-run:"

    private fun status(r: YtDlpRun) = if (r.waiting) "queued" else "downloading"

    private fun name(r: YtDlpRun) = r.title?.ifBlank { null } ?: DownloadRows.host(r.url).ifBlank { r.url }

    /** Rows the list builder understands; the percentage itself travels in [progress]. */
    fun summaries(runs: List<YtDlpRun>): List<AndroidJobSummary> = runs.map { r ->
        val total = r.totalBytes.coerceAtLeast(0L)
        AndroidJobSummary(
            PREFIX + r.workId, r.url, name(r),
            "", null, total.toULong(), (total * r.percent.coerceIn(0, 100) / 100).toULong(), status(r),
            if (r.url.startsWith("magnet:", true)) "Other" else "Video", null, null, false
        )
    }

    /** Live progress for each run, in the engine's shape, so its row and the total-speed card get its speed. */
    fun progress(runs: List<YtDlpRun>): Map<String, AndroidJobProgress> = runs.associate { r ->
        val pct = r.percent.coerceIn(0, 100)
        val total = r.totalBytes.coerceAtLeast(0L)
        PREFIX + r.workId to AndroidJobProgress(
            PREFIX + r.workId, status(r), total.toULong(), (total * pct / 100).toULong(),
            if (r.waiting) 0uL else r.speedBytes.coerceAtLeast(0L).toULong(),
            pct.toDouble(), name(r), null, null, null, emptyList()
        )
    }

    private val sizePattern = Regex("""\bof\s+~?\s*([0-9]+(?:\.[0-9]+)?)\s*([KMGT]?)(i?)B\b""")

    /** The stream size in a yt-dlp progress line ("of ~ 45.67MiB"), in bytes; null without one. */
    fun sizeOf(line: String): Long? = sizePattern.find(line)?.let(::bytes)

    private val speedPattern = Regex("""\bat\s+([0-9]+(?:\.[0-9]+)?)\s*([KMGT]?)(i?)B/s""")

    /**
     * The speed in a yt-dlp progress line ("[download]  23.5% of 45.67MiB at 2.34MiB/s ETA 00:15"),
     * in bytes per second; null when the line has none ("Unknown B/s", other output).
     */
    fun speedOf(line: String): Long? = speedPattern.find(line)?.let(::bytes)

    /** "2.34" "M" "i" to bytes: binary with "i" (yt-dlp's MiB), decimal without (MB). */
    private fun bytes(m: MatchResult): Long? {
        val value = m.groupValues[1].toDoubleOrNull() ?: return null
        val prefix = m.groupValues[2]
        val base = if (m.groupValues[3] == "i") 1024.0 else 1000.0
        // indexOf("") is 0, so plain "B" needs its own case.
        val power = if (prefix.isEmpty()) 0 else "KMGT".indexOf(prefix) + 1
        return (value * base.pow(power)).toLong()
    }
}

/**
 * The entries of a running playlist batch that are not handed over yet (user request 2026-11-27):
 * the whole playlist shows at once, each entry as a pending row until its turn comes.
 */
object PlaylistPending {
    const val PREFIX = "playlist-pending:"

    fun id(file: String, index: Int) = "$PREFIX$file#$index"

    /** The batch file name and entry index of a pending row's id; null for other ids. */
    fun parse(id: String): Pair<String, Int>? {
        if (!id.startsWith(PREFIX)) return null
        val rest = id.removePrefix(PREFIX)
        val file = rest.substringBeforeLast('#', "")
        val index = rest.substringAfterLast('#').toIntOrNull() ?: return null
        return if (file.isEmpty()) null else file to index
    }

    /** Entries from [cursor] on, without unavailable or [cancelled] ones, as queued rows. */
    fun summaries(
        file: String, batch: com.downloadforge.app.extractor.PlaylistBatch, cursor: Int, cancelled: Set<Int>,
    ): List<AndroidJobSummary> = batch.items.withIndex()
        .filter { (i, item) -> i >= cursor && item.skipReason == null && i !in cancelled }
        .map { (i, item) ->
            AndroidJobSummary(
                id(file, i), item.url, item.name, batch.directory, null, 0uL, 0uL, "queued", "Video", null, null, batch.publicOnly
            )
        }
}
