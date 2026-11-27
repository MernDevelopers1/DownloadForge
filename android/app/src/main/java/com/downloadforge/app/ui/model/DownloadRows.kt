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
    val speedText: String,
    val timeLeft: String?,
    val error: String?,
    val segments: List<AndroidSegment>,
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
            else -> 0f
        }
        val ytdlpRun = job.id.startsWith(YtDlpRuns.PREFIX)
        val sizeText = if (ytdlpRun) "${floor(fraction * 100).toInt()}%" else when (kind) {
            RowKind.DONE -> Units.size(if (total > 0) total else done)
            RowKind.QUEUED -> if (total > 0) Units.size(total) else ""
            else -> Units.pair(done, total)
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
            action = if (ytdlpRun) RowAction.STOP else when (kind) {
                RowKind.RUNNING -> RowAction.PAUSE
                RowKind.QUEUED, RowKind.PAUSED -> RowAction.START
                RowKind.DONE -> RowAction.OPEN
                RowKind.FAILED -> RowAction.RETRY
            },
            fraction = fraction,
            percent = floor(fraction * 100).toInt(),
            blocks = blocks(fraction, kind == RowKind.RUNNING),
            downloadedBytes = done,
            totalBytes = total,
            speedBytes = speed,
            sizeText = sizeText,
            speedText = if (ytdlpRun) "yt-dlp" else Units.speed(speed),
            timeLeft = if (total > 0) Units.timeLeft(total - done, speed) else null,
            error = if (kind == RowKind.FAILED) cleanError(live?.errorMessage ?: job.errorMessage) else null,
            segments = live?.segments ?: emptyList(),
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
            val uri = try { java.net.URI(s) } catch (e: Exception) { null }
            val host = uri?.host?.removePrefix("www.").orEmpty()
            val valid = uri != null && uri.scheme?.lowercase() in schemes && host.isNotEmpty()
            val last = uri?.rawPath.orEmpty().trimEnd('/').substringAfterLast('/')
            val name = (try { java.net.URLDecoder.decode(last, "UTF-8") } catch (e: Exception) { last }).ifBlank { host.ifBlank { s } }
            return LinkPreview(name, DownloadRows.ext(name), host, valid)
        }
    }
}

/** A yt-dlp download in WorkManager (video sites): it has no engine job, so it gets a row here. */
data class YtDlpRun(val workId: String, val url: String, val title: String?, val percent: Int)

object YtDlpRuns {
    const val PREFIX = "ytdlp-run:"

    /** Rows the list builder understands: total 100 and the percentage as the done part. */
    fun summaries(runs: List<YtDlpRun>): List<AndroidJobSummary> = runs.map { r ->
        AndroidJobSummary(
            PREFIX + r.workId, r.url, r.title?.ifBlank { null } ?: DownloadRows.host(r.url).ifBlank { r.url },
            "", null, 100uL, r.percent.coerceIn(0, 100).toULong(), "downloading", "Video", null, null, false
        )
    }
}
