package com.downloadforge.app.extractor

import java.net.URI
import java.net.URLEncoder

/** Navigation and handoff policy. Never send non-network or device-local URLs to the engine. */
object BrowserLinks {
    fun networkUrl(raw: String?): String? {
        val value = raw?.trim()?.takeIf { it.length in 1..16384 } ?: return null
        val uri = runCatching { URI(value) }.getOrNull() ?: return null
        val host = uri.host?.lowercase()?.trimEnd('.') ?: return null
        if (uri.userInfo != null || uri.port > 65535 || uri.port == 0) return null
        if (uri.scheme?.lowercase() !in setOf("https", "http") || RoutingRules.isPrivateHost(value)) return null
        if (!host.contains('.') && !host.contains(':') || host == "localhost" ||
            host.endsWith(".local") || host.endsWith(".localhost")) return null
        return value
    }

    fun address(input: String): String? {
        val text = input.trim()
        if (text.isEmpty() || text.length > 16384) return null
        if (Regex("^[a-zA-Z][a-zA-Z0-9+.-]*:").containsMatchIn(text) &&
            !Regex("^[^/: ]+\\.\\w+:\\d+(/|$)").containsMatchIn(text)) return networkUrl(text)
        if (text.startsWith("/") || text.contains('\\')) return null
        return if (text.any { it.isWhitespace() } || !text.substringBefore('/').contains('.')) {
            "https://www.google.com/search?q=" + URLEncoder.encode(text, "UTF-8")
        } else networkUrl("https://$text")
    }

    /** A single video can use the quality picker even before the player starts.
     * Drop recommendation lists and tracking parameters. Never match a feed or sign-in page. */
    fun videoPage(raw: String?): String? {
        val uri = URI(networkUrl(raw) ?: return null)
        if (!uri.scheme.equals("https", true) || uri.port !in setOf(-1, 443)) return null
        val host = uri.host.lowercase().removePrefix("www.").removePrefix("m.")
        val path = uri.rawPath.trimEnd('/')
        fun parameter(name: String) = uri.rawQuery.orEmpty().split('&')
            .firstOrNull { it.startsWith("$name=") }?.substringAfter('=')
        return when (host) {
            "youtube.com", "youtu.be" -> {
                val id = when {
                    host == "youtu.be" -> path.removePrefix("/")
                    path == "/watch" -> parameter("v")
                    path.startsWith("/shorts/") || path.startsWith("/embed/") -> path.substringAfter('/', "").substringAfter('/')
                    else -> null
                } ?: return null
                if (!id.matches(Regex("[a-zA-Z0-9_-]{11}"))) return null
                "https://www.youtube.com/watch?v=$id"
            }
            "facebook.com" -> when {
                path == "/watch" || path == "/video.php" -> {
                    val id = parameter("v")?.takeIf { it.matches(Regex("[0-9]+")) } ?: return null
                    "https://www.facebook.com/watch/?v=$id"
                }
                path.matches(Regex("/(?:[a-zA-Z0-9._-]+/videos|reel)/[0-9]+")) ->
                    "https://www.facebook.com$path/"
                else -> null
            }
            "tiktok.com" -> path.takeIf { it.matches(Regex("/@[a-zA-Z0-9._-]+/video/[0-9]+")) }
                ?.let { "https://www.tiktok.com$it" }
            "x.com", "twitter.com", "mobile.twitter.com" ->
                path.takeIf { it.matches(Regex("/(?:[a-zA-Z0-9_]+|i/web)/status/[0-9]+(?:/video/[0-9]+)?")) }
                    ?.let { "https://x.com$it" }
            else -> null
        }
    }

    fun sameHttpsOrigin(page: String?, target: String): Boolean {
        val a = URI(networkUrl(page) ?: return false)
        val b = URI(networkUrl(target) ?: return false)
        return a.scheme.equals("https", true) && b.scheme.equals("https", true) &&
            a.host.equals(b.host, true) && a.port == b.port
    }

    fun manifest(url: String): Boolean =
        URI(url).path.orEmpty().lowercase().let { it.endsWith(".m3u8") || it.endsWith(".mpd") }

    /** Product pages offer multiple platforms. The user needs to choose the installer link. */
    fun installerPage(url: String): Boolean {
        val uri = URI(networkUrl(url) ?: return false)
        val path = uri.path.trimEnd('/')
        return when (uri.host.lowercase().removePrefix("www.")) {
            "git-scm.com" -> path == "/install/windows" || path == "/downloads/win"
            "chatgpt.com" -> path == "/download"
            else -> false
        }
    }

    // Android's URLUtil can replace an attachment suffix with .bin on opaque redirects.
    fun downloadName(url: String, disposition: String?, mime: String?, guess: String): String {
        val cd = disposition.orEmpty()
        val encoded = Regex("""(?i)(?:^|;)\s*filename\*\s*=\s*UTF-8'[^']*'([^;]+)""").find(cd)
        val decoded = encoded?.let {
            runCatching { java.net.URLDecoder.decode(it.groupValues[1].trim().replace("+", "%2B"), "UTF-8") }.getOrNull()
        }
        val plain = Regex("""(?i)(?:^|;)\s*filename\s*=\s*(?:"([^"]+)"|([^;]+))""").find(cd)
            ?.groupValues?.drop(1)?.firstOrNull { it.isNotBlank() }
        val attachment = (decoded?.takeIf { it.isNotBlank() } ?: plain)?.let(::safeName)
        if (attachment != null && attachment.lastIndexOf('.') > 0) return attachment
        val type = mime.orEmpty().substringBefore(';').trim().lowercase()
        val path = runCatching { URI(url).path }.getOrNull().orEmpty()
        val leaf = safeName(path.substringAfterLast('/'))
        if (leaf != null && RoutingRules.isDirectFile(url) && type in setOf("", "application/octet-stream",
                "binary/octet-stream", "application/x-msdownload", "application/vnd.microsoft.portable-executable",
                "application/x-msdos-program", "application/x-msi")) return leaf
        return safeName(guess) ?: "download.bin"
    }

    fun safeName(input: String): String? = input.substringAfterLast('/').substringAfterLast('\\')
        .replace(Regex("""[\p{Cntrl}\p{Cf}:*?"<>|]"""), "_")
        .trim().trim('.').take(160).ifBlank { null }
}
