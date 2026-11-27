package com.downloadforge.app.ui

import com.downloadforge.app.ui.model.Block
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.RowAction
import com.downloadforge.app.ui.model.RowKind
import com.downloadforge.app.ui.model.Tab
import com.downloadforge.app.ui.model.Units
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary
import uniffi.download_jni.AndroidSegment

/** Board "MobDownloads" / "MobDetail" / "MobEmpty": what each row shows, as plain data. */
class DownloadRowsTest {
    private val mb = 1024L * 1024L

    private fun job(id: String, name: String, status: String, done: Long = 0, total: Long = 0, err: String? = null, url: String = "https://videos.example.com/$name") =
        AndroidJobSummary(id, url, name, "/storage/emulated/0/Download/DownloadForge/Video", null,
            total.toULong(), done.toULong(), status, "Video", if (err != null) "NETWORK" else null, err, false)

    private fun prog(id: String, status: String, done: Long, total: Long, speed: Long, segs: List<AndroidSegment> = emptyList()) =
        AndroidJobProgress(id, status, total.toULong(), done.toULong(), speed.toULong(),
            if (total > 0) done * 100.0 / total else 0.0, "x", null, null, null, segs)

    private val jobs = listOf(
        job("a", "Timber Hut Build.mp4", "downloading", 255 * mb, 412 * mb),
        job("b", "dataset-part-001.zip", "queued", 0, 2150 * mb),
        job("c", "night-drive-mix.mp3", "complete", 142 * mb, 142 * mb),
        job("d", "project-files.zip", "paused", 76 * mb, 86 * mb),
        job("e", "broken.iso", "error", 31 * mb, 100 * mb, err = "no connection"),
    )
    private val progress = mapOf("a" to prog("a", "downloading", 255 * mb, 412 * mb, 13 * mb))

    @Test
    fun kindsAndActionsFollowTheEngineStatus() {
        val rows = DownloadRows.build(jobs, progress).associateBy { it.id }
        assertEquals(RowKind.RUNNING, rows["a"]!!.kind); assertEquals(RowAction.PAUSE, rows["a"]!!.action)
        assertEquals(RowKind.QUEUED, rows["b"]!!.kind); assertEquals(RowAction.START, rows["b"]!!.action)
        assertEquals(RowKind.DONE, rows["c"]!!.kind); assertEquals(RowAction.OPEN, rows["c"]!!.action)
        assertEquals(RowKind.PAUSED, rows["d"]!!.kind); assertEquals(RowAction.START, rows["d"]!!.action)
        assertEquals(RowKind.FAILED, rows["e"]!!.kind); assertEquals(RowAction.RETRY, rows["e"]!!.action)
        // A live "paused" event wins over a stale list entry that still says downloading.
        val paused = DownloadRows.build(listOf(job("a", "x.mp4", "downloading")), mapOf("a" to prog("a", "paused", 1, 2, 0)))
        assertEquals(RowKind.PAUSED, paused.single().kind)
    }

    @Test
    fun tabsSplitTheListLikeTheBoard() {
        val rows = DownloadRows.build(jobs, progress)
        fun ids(t: Tab, q: String = "") = DownloadRows.filter(rows, t, q).map { it.id }
        assertEquals(listOf("a", "b", "c", "d", "e"), ids(Tab.ALL))
        assertEquals(listOf("a", "e"), ids(Tab.ACTIVE))
        assertEquals(listOf("b", "d"), ids(Tab.QUEUED))
        assertEquals(listOf("c"), ids(Tab.DONE))
        assertEquals(listOf("b", "d"), ids(Tab.ALL, "ZIP"))
        assertEquals(listOf("d"), ids(Tab.QUEUED, "project"))
    }

    @Test
    fun sixteenBlocksShowTheShareDoneAndTheActiveEdge() {
        val rows = DownloadRows.build(jobs, progress).associateBy { it.id }
        val running = rows["a"]!!.blocks // 255/412 = 0.62 -> 9 done, 2 active, 5 empty
        assertEquals(16, running.size)
        assertEquals(9, running.count { it == Block.DONE })
        assertEquals(listOf(Block.ACTIVE, Block.ACTIVE, Block.EMPTY), running.subList(9, 12))
        assertEquals(16, rows["c"]!!.blocks.count { it == Block.DONE })
        val paused = rows["d"]!!.blocks // 76/86 = 0.88 -> 14 done, no active edge when nothing runs
        assertEquals(14, paused.count { it == Block.DONE }); assertEquals(0, paused.count { it == Block.ACTIVE })
        assertEquals(16, DownloadRows.blocks(0f, running = false).count { it == Block.EMPTY })
        assertEquals(16, DownloadRows.blocks(1.5f, running = true).count { it == Block.DONE })
    }

    @Test
    fun rowCarriesTheBoardTexts() {
        val rows = DownloadRows.build(jobs, progress).associateBy { it.id }
        val a = rows["a"]!!
        assertEquals("MP4", a.ext); assertEquals("255 / 412 MB", a.sizeText); assertEquals("13 MB/s", a.speedText)
        assertEquals("videos.example.com", a.host)
        assertEquals("example.com", DownloadRows.host("https://user@WWW.Example.com:8443/a b?c"))
        assertEquals("", DownloadRows.host("not a link"))
        assertEquals("2.1 GB", rows["b"]!!.sizeText)
        assertEquals("142 MB", rows["c"]!!.sizeText)
        assertEquals("76 / 86 MB", rows["d"]!!.sizeText)
        assertEquals("no connection", rows["e"]!!.error); assertEquals(31, rows["e"]!!.percent)
        assertEquals("ISO", rows["e"]!!.ext)
        assertEquals("FILE", DownloadRows.ext("README")); assertEquals("WEBM", DownloadRows.ext("clip.webm")); assertEquals("TAR", DownloadRows.ext("a.tar"))
    }

    @Test
    fun totalsCountRunningAndWaitingDownloads() {
        val rows = DownloadRows.build(jobs, progress + ("x" to prog("x", "downloading", 1, 2, 2 * mb)))
        val t = DownloadRows.totals(rows)
        assertEquals(13 * mb, t.speedBytes); assertEquals(1, t.active); assertEquals(2, t.queued)
    }

    @Test
    fun unitsReadLikeTheBoard() {
        assertEquals("86.4 MB", Units.size((86.4 * mb).toLong()))
        assertEquals("1.8 / 5.9 GB", Units.pair((1.8 * 1024 * mb).toLong(), (5.9 * 1024 * mb).toLong()))
        assertEquals("255 MB", Units.pair(255 * mb, 0))
        assertEquals("12.4 MB/s", Units.speed((12.4 * mb).toLong()))
        assertEquals("512 B", Units.size(512)); assertEquals("1 KB", Units.size(1024))
        assertEquals("00:12", Units.timeLeft(12 * mb, mb)); assertEquals("1:01:01", Units.timeLeft(3661, 1))
        assertNull(Units.timeLeft(10, 0))
    }

    @Test
    fun connectionCellsFillFromEachSegment() {
        val segs = listOf(
            AndroidSegment(0u, 0uL, 100uL, 100uL, true),
            AndroidSegment(1u, 100uL, 200uL, 50uL, false),
            AndroidSegment(2u, 200uL, 300uL, 0uL, false),
        )
        val cells = DownloadRows.cells(segs)
        assertEquals(listOf(1f, 0.5f, 0f), cells.map { it.fill })
        assertEquals(listOf(true, false, false), cells.map { it.done })
    }

    // User report 2026-11-25: a yt-dlp download (video sites) had no row until something else
    // refreshed the list. A running yt-dlp job is now a row of its own, with its percentage.
    @Test
    fun aRunningYtDlpJobIsARowWithItsPercentage() {
        val list = listOf(
            com.downloadforge.app.ui.model.YtDlpRun("w1", "https://www.youtube.com/watch?v=x", "Big Buck Bunny", 62),
            com.downloadforge.app.ui.model.YtDlpRun("w2", "https://www.tiktok.com/@a/video/1", null, 0),
        )
        // The app passes the runs' live progress with them (the percentage travels there).
        val runs = com.downloadforge.app.ui.model.YtDlpRuns.summaries(list)
        val rows = DownloadRows.build(runs + jobs, progress + com.downloadforge.app.ui.model.YtDlpRuns.progress(list))
        val r = rows.first()
        assertEquals("ytdlp-run:w1", r.id); assertEquals("Big Buck Bunny", r.name)
        assertEquals(RowKind.RUNNING, r.kind); assertEquals(RowAction.STOP, r.action)
        assertEquals("62%", r.sizeText); assertEquals(62, r.percent)
        assertEquals(9, r.blocks.count { it == Block.DONE })
        assertEquals("tiktok.com", rows[1].name)
        assertEquals(listOf("ytdlp-run:w1", "ytdlp-run:w2", "a", "e"), DownloadRows.filter(rows, Tab.ACTIVE).map { it.id })
        assertEquals(3, DownloadRows.totals(rows).active)
    }

    // User report 2026-11-25: the engine lists oldest first and finished yt-dlp files were added
    // at the very end, so a new download sat below everything else and looked missing.
    @Test
    fun theListIsNewestFirstWithUnfinishedOnTop() {
        val old = job("old", "old.zip", "complete", 1, 1)
        val running = job("run", "run.iso", "downloading", 1, 2)
        val newer = job("new", "new.mp3", "complete", 1, 1)
        val ytdlp = job("ytdlp:/v.mp4", "v.mp4", "complete", 1, 1)
        val failed = job("ytdlp-failed:1", "f.mp4", "error", 0, 0)
        val paused = job("p", "p.zip", "paused", 1, 2)
        val running2 = job("run2", "run2.iso", "probing", 0, 0)
        val time = mapOf("old" to 1000L, "new" to 3000L, "ytdlp:/v.mp4" to 2000L)
        val sorted = DownloadRows.newestFirst(listOf(old, running, paused, newer, running2), listOf(ytdlp, failed)) { time[it.id] ?: 0L }
        // User request 2026-11-25: every download in progress on top (newest first), so its progress shows.
        assertEquals(listOf("run2", "run", "ytdlp-failed:1", "p", "new", "ytdlp:/v.mp4", "old"), sorted.map { it.id })
    }

    // Seen on the phone: "Try again in a minute.. 0% saved." (doubled stop, and nothing was saved).
    @Test
    fun failureTextHasOneStopAndSavedShareOnlyWhenSomethingWasSaved() {
        assertEquals("Try again in a minute", DownloadRows.cleanError(" Try again in a minute. "))
        assertEquals("no connection", DownloadRows.cleanError("no connection"))
        assertEquals(null, DownloadRows.cleanError("  ..  "))
        assertEquals(31, DownloadRows.build(jobs, progress).first { it.id == "e" }.savedPercent)
        assertEquals(null, DownloadRows.build(listOf(job("z", "z.zip", "error", 0, 100, err = "x")), emptyMap()).single().savedPercent)
    }

    @Test
    fun savedFolderIsDownloadsInsideThePublicDownloadsTree() {
        assertNull(DownloadRows.folderName("/storage/emulated/0/Download/DownloadForge/Video"))
        assertNull(DownloadRows.folderName("/storage/emulated/0/Download"))
        assertEquals("Movies", DownloadRows.folderName("/storage/emulated/0/Movies"))
        assertEquals("films", DownloadRows.folderName("/sdcard/films/"))
    }

    // User report 2026-11-27: the total-speed card stayed at 0 while a video downloaded, and the
    // row said "yt-dlp" instead of a speed. yt-dlp prints its speed; the row and the card show it.
    @Test
    fun ytDlpProgressLinesGiveTheSpeed() {
        val y = com.downloadforge.app.ui.model.YtDlpRuns
        assertEquals((2.34 * mb).toLong(), y.speedOf("[download]  23.5% of   45.67MiB at    2.34MiB/s ETA 00:15"))
        assertEquals(512L * 1024, y.speedOf("[download]  50.0% of ~ 120.00MiB at  512.00KiB/s ETA 01:40 (frag 5/30)"))
        assertEquals((1.5 * 1024 * mb).toLong(), y.speedOf("[download]  1.0% of 4.00GiB at 1.50GiB/s ETA 00:02"))
        assertEquals(800L, y.speedOf("[download]   0.1% of 10.00MiB at  800.00B/s ETA 03:20"))
        assertEquals(2_000_000L, y.speedOf("[download]  9.0% of 100MB at 2.00MB/s ETA 00:45"))
        assertNull(y.speedOf("[download]   0.0% of   45.67MiB at  Unknown B/s ETA Unknown"))
        assertNull(y.speedOf("[youtube] x: Downloading webpage"))
        assertNull(y.speedOf(""))
    }

    @Test
    fun aYtDlpRunShowsItsSpeedOnTheRowAndInTheTotal() {
        val y = com.downloadforge.app.ui.model.YtDlpRuns
        val runs = listOf(
            com.downloadforge.app.ui.model.YtDlpRun("w1", "https://www.youtube.com/watch?v=x", "Clip", 40, speedBytes = 3 * mb),
            com.downloadforge.app.ui.model.YtDlpRun("w2", "https://www.youtube.com/watch?v=y", "Starting", 0),
        )
        val rows = DownloadRows.build(y.summaries(runs) + jobs, progress + y.progress(runs)).associateBy { it.id }
        val r = rows.getValue("ytdlp-run:w1")
        assertEquals(RowKind.RUNNING, r.kind); assertEquals(40, r.percent); assertEquals("40%", r.sizeText)
        assertEquals(3 * mb, r.speedBytes); assertEquals("3 MB/s", r.speedText); assertEquals("40%", r.progressText)
        // The bytes left are unknown (the row counts percent), so no made-up time left.
        assertNull(r.timeLeft)
        // No speed printed yet: the row still says what is downloading it.
        assertEquals("yt-dlp", rows.getValue("ytdlp-run:w2").speedText)
        // Engine job "a" at 13 MB/s plus the video at 3 MB/s.
        assertEquals(16 * mb, DownloadRows.totals(rows.values.toList()).speedBytes)
    }

    // A video waiting for a free slot (parallel downloads limit) is queued, not running.
    @Test
    fun aWaitingYtDlpRunIsQueued() {
        val y = com.downloadforge.app.ui.model.YtDlpRuns
        val runs = listOf(com.downloadforge.app.ui.model.YtDlpRun("w1", "https://www.youtube.com/watch?v=x", "Clip", 0, waiting = true))
        val r = DownloadRows.build(y.summaries(runs), y.progress(runs)).single()
        assertEquals(RowKind.QUEUED, r.kind); assertEquals(RowAction.STOP, r.action); assertEquals(0L, r.speedBytes)
        assertEquals(1, DownloadRows.totals(listOf(r)).queued)
    }

    // User request 2026-11-27: each row says how far it is in percent and in MB.
    @Test
    fun rowsShowThePercentageAndTheSizes() {
        val rows = DownloadRows.build(jobs, progress).associateBy { it.id }
        assertEquals("61% · 255 / 412 MB", rows.getValue("a").progressText)
        assertEquals("88% · 76 / 86 MB", rows.getValue("d").progressText)
        // Unknown total: only what is saved so far.
        val open = DownloadRows.build(listOf(job("u", "u.bin", "downloading")), mapOf("u" to prog("u", "downloading", 5 * mb, 0, mb))).single()
        assertEquals("5 MB", open.progressText)
        // A video whose size yt-dlp printed: real sizes, the percent from yt-dlp.
        val y = com.downloadforge.app.ui.model.YtDlpRuns
        val runs = listOf(com.downloadforge.app.ui.model.YtDlpRun("w", "https://www.youtube.com/watch?v=x", "Clip", 40, speedBytes = mb, totalBytes = 100 * mb))
        val v = DownloadRows.build(y.summaries(runs), y.progress(runs)).single()
        assertEquals("40% · 40 / 100 MB", v.progressText); assertEquals("40 / 100 MB", v.sizeText); assertEquals(40, v.percent)
        assertEquals("01:00", v.timeLeft)
        assertEquals(100L * mb, y.sizeOf("[download]  40.0% of ~ 100.00MiB at 1.00MiB/s ETA 01:00"))
        assertNull(y.sizeOf("[download]  40.0% at 1.00MiB/s"))
    }

    // User request 2026-11-27: a whole playlist shows at once; entries not handed over yet wait as "pending".
    @Test
    fun playlistEntriesNotHandedOverYetArePendingRows() {
        val batch = com.downloadforge.app.extractor.PlaylistBatch(
            "Mix", "/sdcard/Download/DownloadForge/Mix", "720p", 4, true, true,
            listOf(
                com.downloadforge.app.extractor.PlaylistBatch.Item("https://www.youtube.com/watch?v=a", "001 - A", null),
                com.downloadforge.app.extractor.PlaylistBatch.Item("https://www.youtube.com/watch?v=b", "002 - Private", "private"),
                com.downloadforge.app.extractor.PlaylistBatch.Item("https://www.youtube.com/watch?v=c", "003 - C", null),
                com.downloadforge.app.extractor.PlaylistBatch.Item("https://www.youtube.com/watch?v=d", "004 - D", null),
            )
        )
        val p = com.downloadforge.app.ui.model.PlaylistPending
        // Entry 1 was handed over (cursor 1), entry 2 is unavailable, entry 4 was cancelled.
        val pending = p.summaries("x.batch", batch, cursor = 1, cancelled = setOf(3))
        assertEquals(listOf("playlist-pending:x.batch#2"), pending.map { it.id })
        assertEquals("x.batch" to 2, p.parse(pending.single().id))
        assertNull(p.parse("ytdlp-run:1"))
        val r = DownloadRows.build(pending, emptyMap()).single()
        assertEquals("003 - C", r.name); assertEquals(RowKind.QUEUED, r.kind); assertEquals(RowAction.STOP, r.action)
        assertEquals(true, r.pending); assertEquals(0L, r.speedBytes)
        assertEquals(listOf("playlist-pending:x.batch#2"), DownloadRows.filter(listOf(r), Tab.QUEUED).map { it.id })
    }
}
