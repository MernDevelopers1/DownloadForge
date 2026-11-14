package com.downloadforge.app.extractor

object PlaylistOptions {
    data class Entry(
        val id: String,
        val title: String,
        val url: String,
        val duration: Double? = null,
        val unavailableReason: String? = null,
    )

    data class Playlist(
        val id: String,
        val title: String,
        val url: String,
        val entries: List<Entry>,
    )

    fun isPlaylistUrl(url: String): Boolean {
        val u = url.trim().lowercase()
        if (u.contains("list=")) return true
        if (u.contains("youtube.com/playlist") || u.contains("youtu.be/playlist")) return true
        if (u.contains("youtube.com/") && (u.contains("/videos") || u.contains("/shorts"))) return true
        return false
    }

    fun isVideoInPlaylistUrl(url: String): Boolean {
        val u = url.trim().lowercase()
        val hasList = u.contains("list=")
        val hasVideo = u.contains("v=") || u.contains("watch?") || u.contains("youtu.be/")
        return hasList && hasVideo
    }

    fun parseRangeString(range: String, maxIndex: Int): Set<Int> {
        if (maxIndex <= 0) return emptySet()
        val result = mutableSetOf<Int>()
        for (part in range.split(',')) {
            val p = part.trim()
            if (p.isEmpty()) continue
            if (p.contains('-')) {
                val dash = p.split('-')
                if (dash.size == 2) {
                    val start = dash[0].trim().toIntOrNull()
                    val end = dash[1].trim().toIntOrNull()
                    if (start != null && end != null) {
                        val s = maxOf(1, start)
                        val e = minOf(maxIndex, end)
                        for (i in s..e) {
                            result.add(i)
                        }
                    }
                }
            } else {
                val v = p.toIntOrNull()
                if (v != null && v in 1..maxIndex) {
                    result.add(v)
                }
            }
        }
        return result
    }

    fun formatPlaylistFilename(index: Int, totalCount: Int, title: String): String {
        val pad = if (totalCount >= 1000) 4 else 3
        val num = index.toString().padStart(pad, '0')
        return "$num - $title"
    }

    /**
     * Evaluates a quality rule (e.g. "720p", "1080p", "Audio only") against an entry's available options.
     * For "720p", selects the highest available resolution <= 720p.
     * Returns null (Skipped) if no format is <= target height.
     */
    fun selectQualityOption(rule: String, options: List<QualityOptions.Option>): QualityOptions.Option? {
        val trimmed = rule.trim()
        if (trimmed.equals("audio only", ignoreCase = true) || trimmed.startsWith("audio", ignoreCase = true)
            || trimmed.equals("mp3", ignoreCase = true) || trimmed.equals("m4a", ignoreCase = true)) {
            return options.firstOrNull { it.audioOnly }
        }
        val targetHeight = if (trimmed.endsWith("p", ignoreCase = true)) {
            trimmed.dropLast(1).toIntOrNull()
        } else {
            trimmed.toIntOrNull()
        } ?: return null

        val videoOptions = options.filter { !it.audioOnly }
        fun optionHeight(opt: QualityOptions.Option): Int? =
            opt.mergeHeight ?: opt.direct?.shortSide ?: opt.direct?.height

        val matching = videoOptions.filter {
            val h = optionHeight(it)
            h != null && h <= targetHeight
        }
        return matching.maxByOrNull { optionHeight(it)!! }
    }
}
