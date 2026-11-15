package com.downloadforge.app.extractor

import java.net.URI

/** Pure decisions behind the download router; no Android types, so JVM tests cover them. */
object RoutingRules {
    private val FILE_EXT = Regex(
        "\\.(mp4|m4v|mkv|webm|mov|avi|mp3|m4a|aac|flac|wav|ogg|opus|zip|rar|7z|tar|gz|xz|bz2|apk|exe|msi|dmg|iso|pdf|epub|docx?|xlsx?|pptx?|txt|csv|json|xml|log|rtf|jpg|jpeg|png|gif|webp|m3u8|mpd|bin|deb|rpm|appimage|torrent)$",
        RegexOption.IGNORE_CASE
    )

    /** A link that names a file (by extension) goes straight to the engine, no extractor. */
    fun isDirectFile(url: String): Boolean {
        val path = try { URI(url).path } catch (_: Exception) { null } ?: return false
        return FILE_EXT.containsMatchIn(path)
    }

    /** The origin refused our engine (CDN bound to yt-dlp's session): let yt-dlp download it. */
    fun engineRefused(message: String?): Boolean =
        message != null && Regex("HTTP status (401|403|429)").containsMatchIn(message)

    fun needsLogin(error: String?): Boolean =
        error != null && Regex("login required|locked behind the login|--cookies|sign in to confirm|age.?restricted", RegexOption.IGNORE_CASE).containsMatchIn(error)

    /** The phone could not reach the site: say so; never fall back to downloading something unasked. */
    fun isNetworkError(error: String?): Boolean =
        error != null && Regex(
            "Errno (7|101|110|111|113)\\]|timed out|Network is unreachable|name resolution|No address associated|Connection reset|Failed to resolve",
            RegexOption.IGNORE_CASE
        ).containsMatchIn(error)

    fun unsupportedSite(error: String?): Boolean =
        error != null && error.contains("Unsupported URL", ignoreCase = true)

    /** cookies.txt (Netscape format) from "name=value; name2=value2" headers, one per site. */
    fun netscapeCookies(byDomain: Map<String, String?>, expiresEpochSeconds: Long): String {
        val sb = StringBuilder("# Netscape HTTP Cookie File\n")
        for ((domain, header) in byDomain) {
            if (header.isNullOrBlank()) continue
            for (pair in header.split(";")) {
                val p = pair.trim()
                val eq = p.indexOf('=')
                if (eq <= 0) continue
                val name = p.substring(0, eq).trim()
                val value = p.substring(eq + 1).trim()
                if (name.isEmpty() || name.any { it == '\t' || it == '\n' } || value.any { it == '\t' || it == '\n' }) continue
                sb.append(".").append(domain.removePrefix(".")).append("\tTRUE\t/\tTRUE\t")
                    .append(expiresEpochSeconds).append('\t').append(name).append('\t').append(value).append('\n')
            }
        }
        return sb.toString()
    }

    /**
     * Shared links are public-only (A5.15). The engine checks that itself; yt-dlp does not, so a
     * shared link to a loopback/LAN host never reaches yt-dlp. (The engine's DNS-level check
     * still guards the engine path.)
     */
    fun isPrivateHost(url: String): Boolean {
        val uri = try { URI(url) } catch (_: Exception) { return true }
        if (uri.scheme?.lowercase() !in setOf("http", "https")) return true
        val host = (uri.host ?: return true).lowercase().trim('[', ']')
        if (host == "localhost" || host.endsWith(".localhost") || host.endsWith(".local") || host.endsWith(".lan") || host.endsWith(".internal")) return true
        if (host == "::1" || host.startsWith("fc") || host.startsWith("fd") || host.startsWith("fe80")) return host.contains(':')
        val parts = host.split('.').map { it.toIntOrNull() }
        if (parts.size != 4 || parts.any { it == null || it !in 0..255 }) return false
        val (a, b) = parts[0]!! to parts[1]!!
        return a == 10 || a == 127 || a == 0 || (a == 169 && b == 254) || (a == 172 && b in 16..31) ||
            (a == 192 && b == 168) || (a == 100 && b in 64..127)
    }

    /** Formats for yt-dlp merging: prefer H.264 + AAC up to the given height, then any, merge to MP4. */
    fun preferredFormat(height: Int? = null): String {
        return if (height != null && height > 0) {
            "bv*[height<=$height][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=$height]+ba/b[height<=$height]/bv*+ba/b"
        } else {
            "bv*[vcodec^=avc1]+ba[ext=m4a]/bv*+ba/b"
        }
    }
}
