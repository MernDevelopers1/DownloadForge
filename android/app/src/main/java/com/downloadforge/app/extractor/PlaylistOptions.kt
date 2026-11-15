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

    private fun uri(url: String): java.net.URI? =
        try { java.net.URI(url.trim()) } catch (e: Exception) { null }

    // YouTube only: other sites' links are never routed to the playlist flow by their query string.
    private fun isYoutubeHost(host: String?): Boolean {
        val h = host?.lowercase() ?: return false
        return h == "youtube.com" || h.endsWith(".youtube.com") || h == "youtu.be"
    }

    private fun queryParams(u: java.net.URI): List<Pair<String, String>> =
        (u.rawQuery ?: "").split('&').filter { it.isNotEmpty() }.map {
            val k = it.substringBefore('=')
            val v = if (it.contains('=')) it.substringAfter('=') else ""
            k to v
        }

    private val channelTab = Regex("^/(@[^/]+|channel/[^/]+|c/[^/]+|user/[^/]+)/(videos|shorts|streams)/?$", RegexOption.IGNORE_CASE)

    fun isPlaylistUrl(url: String): Boolean {
        val u = uri(url) ?: return false
        if (!isYoutubeHost(u.host)) return false
        if (queryParams(u).any { it.first == "list" && it.second.isNotEmpty() }) return true
        // A channel's tab (/@name/videos, ...), not a single /shorts/ID.
        return channelTab.matches(u.path ?: "")
    }

    fun isVideoInPlaylistUrl(url: String): Boolean {
        val u = uri(url) ?: return false
        if (!isYoutubeHost(u.host)) return false
        val q = queryParams(u)
        if (q.none { it.first == "list" && it.second.isNotEmpty() }) return false
        if (u.host.lowercase() == "youtu.be") return (u.path ?: "").length > 1
        return q.any { it.first == "v" && it.second.isNotEmpty() }
    }

    /** "This video": the same link without its playlist parameters (list, index, start_radio). */
    fun withoutPlaylist(url: String): String {
        val u = uri(url) ?: return url
        val kept = queryParams(u).filter { it.first !in setOf("list", "index", "start_radio", "pp") }
        val query = kept.joinToString("&") { if (it.second.isEmpty()) it.first else "${it.first}=${it.second}" }
        val base = url.trim().substringBefore('?').substringBefore('#')
        return if (query.isEmpty()) base else "$base?$query"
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
