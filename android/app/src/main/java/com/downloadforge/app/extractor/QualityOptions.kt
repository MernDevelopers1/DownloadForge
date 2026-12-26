package com.downloadforge.app.extractor

import java.util.Locale

/**
 * yt-dlp's format list → the rows of the quality popup: one row per resolution, plus "Audio only".
 * Pure (no Android or JSON types) so JVM tests cover it.
 *
 * A row is either one file the engine downloads ([Option.direct]: video and audio in one stream,
 * over HTTP or HLS) or a resolution that only exists as separate video and audio streams, which
 * yt-dlp downloads and ffmpeg merges ([Option.mergeHeight]).
 */
object QualityOptions {
    data class Format(
        val id: String,
        val url: String,
        val ext: String,
        val protocol: String,
        val width: Int?,
        val height: Int?,
        val fps: Double?,
        val note: String?,
        val vcodec: String?,
        val acodec: String?,
        val sizeBytes: Long?,
        val tbr: Double?,
        val headersJson: String? = null,
        /** yt-dlp's `resolution == "audio only"` or `video_ext == "none"`, set even when `vcodec` is absent. */
        val audioOnlyHint: Boolean = false,
    ) {
        /** yt-dlp writes "none" for a missing track; an absent codec means "unknown", i.e. probably both. */
        val hasVideo get() = vcodec != "none" && !audioOnlyHint && !(vcodec == null && ext in AUDIO_EXTS)
        val hasAudio get() = acodec != "none"
        /** A selectable rendition can still be a playlist. It needs a stream worker. */
        val engineCanDownload get() = protocol.isEmpty() || protocol in setOf("https", "http", "m3u8", "m3u8_native")
        val isPlaylist get() = protocol.startsWith("m3u8", ignoreCase = true) ||
            runCatching { BrowserLinks.manifest(url) }.getOrDefault(false)
        /** The short side, which is what people call "720p" (a 720×1280 reel is 720p). */
        val shortSide: Int? get() = if (width != null && height != null && width > 0 && height > 0) minOf(width, height) else height
    }

    data class Option(
        val label: String,
        val detail: String,
        val sizeBytes: Long?,
        val direct: Format? = null,
        val mergeHeight: Int? = null,
        val audioOnly: Boolean = false,
        val audioSource: Format? = null,
    )

    private val AUDIO_EXTS = setOf("m4a", "mp3", "aac", "opus", "ogg", "oga", "flac", "wav")

    // Prefer a small combined file when the player supplies no standalone audio file.
    fun forPage(url: String, formats: List<Format>): List<Option> {
        val options = build(formats)
        val page = BrowserLinks.videoPage(url) ?: return options
        if (!page.startsWith("https://x.com/") && !page.startsWith("https://www.tiktok.com/")) return options
        if (options.any { it.audioOnly && it.direct?.isPlaylist == false }) return options
        val source = options.mapNotNull { it.direct }.filter {
            it.hasVideo && it.hasAudio && !it.isPlaylist && it.ext == "mp4" &&
                (it.acodec == null || it.acodec == "aac" || it.acodec.startsWith("mp4a"))
        }.minByOrNull { it.shortSide ?: Int.MAX_VALUE } ?: return options
        return options.filterNot { it.audioOnly } + Option(
            "Audio only", "M4A from a temporary video download", null, audioOnly = true, audioSource = source
        )
    }

    fun build(formats: List<Format>): List<Option> {
        val usable = formats.filter { it.url.isNotBlank() && it.ext != "mhtml" && (it.hasVideo || it.hasAudio) }
        val audios = usable.filter { !it.hasVideo && it.hasAudio }
        val bestAudio = audios.maxWithOrNull(compareBy<Format>(
            { it.engineCanDownload }, { it.acodec?.startsWith("mp4a") == true }, { it.ext == "m4a" }, { it.tbr ?: 0.0 }
        ))
        // A watermarked copy is only offered when there is nothing else (TikTok's "download" format).
        val allVideos = usable.filter { it.hasVideo }
        val clean = allVideos.filterNot { (it.note ?: "").contains("watermark", ignoreCase = true) }
        val videos = clean.ifEmpty { allVideos }

        val rows = mutableListOf<Pair<Int, Option>>()
        // With a height: one row per short side ("1080p"), whatever the codecs and containers.
        for ((side, group) in videos.filter { it.shortSide != null }.groupBy { it.shortSide!! }) {
            val label = "${side}p"
            val direct = group.filter { it.hasAudio && it.engineCanDownload }.maxWithOrNull(directOrder)
            val option = if (direct != null) {
                Option(label + fpsSuffix(direct), describe(direct.ext, direct.sizeBytes, merged = false), direct.sizeBytes, direct = direct)
            } else if (bestAudio != null || group.any { it.hasAudio }) {
                val video = group.maxWithOrNull(directOrder)!!
                val size = if (video.hasAudio) video.sizeBytes else sum(video.sizeBytes, bestAudio?.sizeBytes)
                Option(label, describe("mp4", size, merged = true), size, mergeHeight = video.height ?: side)
            } else {
                continue // a silent video-only stream with no audio to merge is not a useful choice
            }
            rows += side to option
        }
        // Without a height (Facebook "sd"/"hd"): one row per note, single files only.
        val unsized = videos.filter { it.shortSide == null && it.hasAudio && it.engineCanDownload }
        for ((note, group) in unsized.groupBy { (it.note ?: it.id).lowercase(Locale.ROOT) }) {
            if (rows.isNotEmpty() && group.all { it.note == null }) continue // nameless duplicates of sized rows
            val f = group.maxWithOrNull(directOrder)!!
            rows += -1 to Option(note.uppercase(Locale.ROOT), describe(f.ext, f.sizeBytes, merged = false), f.sizeBytes, direct = f)
        }

        val result = rows.sortedWith(compareByDescending<Pair<Int, Option>> { it.first }.thenByDescending { it.second.direct?.tbr ?: 0.0 })
            .map { it.second }.toMutableList()
        if (bestAudio != null && bestAudio.engineCanDownload) {
            result += Option(
                "Audio only", describe(bestAudio.ext, bestAudio.sizeBytes, merged = false), bestAudio.sizeBytes,
                direct = bestAudio, audioOnly = true
            )
        }
        return result
    }

    /** Among single files of one resolution: no watermark, H.264, MP4, plain HTTP, then bitrate. */
    private val directOrder = compareBy<Format>(
        { !(it.note ?: "").contains("watermark", ignoreCase = true) },
        { it.hasAudio },
        { it.vcodec?.startsWith("avc") == true || it.vcodec?.startsWith("h264") == true },
        { it.ext == "mp4" },
        { it.protocol.startsWith("http") },
        { it.tbr ?: 0.0 },
    )

    private fun fpsSuffix(format: Format): String {
        val fps = format.fps ?: return ""
        return if (fps > 31) fps.toInt().toString() else ""
    }

    private fun sum(a: Long?, b: Long?): Long? = if (a == null || b == null) a else a + b

    private fun describe(ext: String, size: Long?, merged: Boolean): String =
        listOfNotNull(ext.uppercase(Locale.ROOT), size?.let(::humanSize), if (merged) "video + audio merged" else null)
            .joinToString(" · ")

    /**
     * The yt-dlp `-f` selector for a single-file row when the engine refused its URL (ADR-0007):
     * that same format by id, then (only when it has a height) the same height. Never "best":
     * a row without a height (Facebook "sd") gets its id alone. Null for merged rows (they pass
     * their height) and when there is nothing safe to ask for.
     */
    fun fallbackFormat(option: Option): String? {
        val direct = option.direct ?: return null
        val id = direct.id.takeIf { PLAIN_ID.matches(it) }
        val tail = when {
            option.audioOnly -> "ba[ext=m4a]/ba"
            direct.height != null && direct.height > 0 -> RoutingRules.preferredFormat(direct.height)
            else -> null
        }
        return listOfNotNull(id, tail).joinToString("/").ifEmpty { null }
    }

    /** A format id with no yt-dlp selector syntax (`/ + , [ ] ( ) *`, spaces...). */
    private val PLAIN_ID = Regex("^[A-Za-z0-9_.:-]+$")

    /** "Title [720p].mp4"; "Title.m4a" for audio. */
    fun fileName(title: String, option: Option): String {
        val ext = option.direct?.ext?.ifBlank { null } ?: if (option.audioOnly) "m4a" else "mp4"
        return if (option.audioOnly) "$title.$ext" else "$title [${option.label}].$ext"
    }

    /** [name] ending in the chosen format's extension (a playlist entry's "001 - Title" has none). */
    fun withExtension(name: String, option: Option): String {
        val ext = option.direct?.ext?.ifBlank { null } ?: if (option.audioOnly) "m4a" else "mp4"
        return if (name.endsWith(".$ext", ignoreCase = true)) name else "$name.$ext"
    }

    fun humanSize(bytes: Long): String = when {
        bytes >= 1L shl 30 -> String.format(Locale.ROOT, "%.2f GB", bytes / (1L shl 30).toDouble())
        bytes >= 1L shl 20 -> String.format(Locale.ROOT, "%.1f MB", bytes / (1L shl 20).toDouble())
        else -> String.format(Locale.ROOT, "%d KB", (bytes + 1023) / 1024)
    }
}
