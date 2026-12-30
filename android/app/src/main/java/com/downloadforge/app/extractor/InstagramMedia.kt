package com.downloadforge.app.extractor

import java.io.File
import java.math.BigInteger
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL

/**
 * Instagram posts that are not videos: single photos, "photos with music" (which look like reels
 * in the app but have no video file) and carousels. yt-dlp refuses these with "There is no video
 * in this post", so the router asks Instagram's media-info endpoint with the in-app sign-in
 * cookies and queues every item (photo or video) to the engine.
 */
object InstagramMedia {
    data class Candidate(val url: String, val width: Int, val height: Int)
    data class Item(val url: String, val filename: String)
    data class Media(val isVideo: Boolean, val candidates: List<Candidate>)
    data class Post(val user: String, val shortcode: String, val medias: List<Media>)

    private const val ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    private const val WEB_APP_ID = "936619743392459"
    private const val USER_AGENT =
        "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36"

    /** The shortcode of a post/reel link (`/p/X`, `/reel/X`, `/reels/X`, `/tv/X`, `/user/p/X`), else null. */
    fun shortcode(url: String): String? {
        val uri = try { URI(url) } catch (_: Exception) { return null }
        val host = uri.host?.lowercase() ?: return null
        if (host != "instagram.com" && !host.endsWith(".instagram.com")) return null
        val parts = (uri.path ?: return null).split('/').filter { it.isNotEmpty() }
        if (parts.firstOrNull() == "share") return null
        val i = parts.indexOfFirst { it == "p" || it == "reel" || it == "reels" || it == "tv" }
        val code = parts.getOrNull(i + 1)?.takeIf { i >= 0 } ?: return null
        return code.takeIf { c -> c.isNotEmpty() && c.all { it in ALPHABET } }
    }

    private fun trustedPage(uri: URI): Boolean =
        uri.scheme.equals("https", true) && uri.host?.lowercase() in
            setOf("instagram.com", "www.instagram.com", "m.instagram.com") &&
            uri.userInfo == null && uri.port in setOf(-1, 443)

    fun browserPost(url: String): String? {
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        if (!trustedPage(uri) || (shortcode(url) == null && !uri.path.startsWith("/share/"))) return null
        return url.substringBefore('?').substringBefore('#')
    }

    /** Only an actual post is a media lookup target. Never pass a login redirect,
     * a profile, or a full tracking query from the browser to the extractor. */
    fun lookupPost(url: String): String? {
        val post = browserPost(url) ?: return null
        if (shortcode(post) == null) return null
        val path = URI(post).rawPath
        if (!Regex("""/(?:[a-zA-Z0-9._]+/)?(?:reels?|p|tv)/[a-zA-Z0-9_-]+/?""").matches(path)) return null
        return post
    }

    /** Shared links contain an opaque redirect token, not the post shortcode. */
    fun resolveShare(url: String, location: (URI) -> String? = ::redirect): String {
        var current = runCatching { URI(url) }.getOrNull() ?: return url
        if (!trustedPage(current) || !current.path.startsWith("/share/")) return url
        val visited = mutableSetOf<URI>()
        repeat(4) {
            if (!visited.add(current)) return url
            val next = runCatching { location(current)?.let { current.resolve(it) } }.getOrNull() ?: return url
            if (!trustedPage(next)) return url
            if (shortcode(next.toString()) != null) return next.toString()
            if (!next.path.startsWith("/share/")) return url
            current = next
        }
        return url
    }

    private fun redirect(uri: URI): String? {
        val conn = uri.toURL().openConnection() as HttpURLConnection
        return try {
            conn.instanceFollowRedirects = false
            conn.connectTimeout = 5000
            conn.readTimeout = 5000
            conn.setRequestProperty("User-Agent", USER_AGENT)
            if (conn.responseCode in setOf(301, 302, 303, 307, 308)) conn.getHeaderField("Location") else null
        } finally {
            conn.disconnect()
        }
    }

    /** Instagram's numeric media id: the shortcode read as base-64 with the URL-safe alphabet. */
    fun mediaId(shortcode: String): String {
        var n = BigInteger.ZERO
        val sixtyFour = BigInteger.valueOf(64)
        for (c in shortcode) n = n.multiply(sixtyFour).add(BigInteger.valueOf(ALPHABET.indexOf(c).toLong()))
        return n.toString()
    }

    /** The largest rendition. */
    fun best(candidates: List<Candidate>): Candidate? = candidates.maxByOrNull { it.width.toLong() * it.height }

    /** The served format: Instagram's CDN converts to `stp=…dst-<fmt>…` whatever the path says (`.heic` paths serve JPEG). */
    fun extensionOf(url: String, fallback: String): String {
        val uri = try { URI(url) } catch (_: Exception) { null }
        val stp = uri?.rawQuery?.split('&')?.firstOrNull { it.startsWith("stp=") }.orEmpty()
        Regex("dst-(jpg|jpeg|png|webp)").find(stp)?.let { return it.groupValues[1] }
        val path = uri?.path.orEmpty()
        val ext = path.substringAfterLast('.', "").lowercase()
        return if (ext in setOf("jpg", "jpeg", "png", "webp", "heic", "mp4")) ext else fallback
    }

    /** `user_SHORTCODE.jpg`, or `user_SHORTCODE_2.jpg` for the 2nd item of a carousel. */
    fun fileName(user: String, shortcode: String, index: Int, total: Int, ext: String): String {
        val safeUser = user.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "instagram" }
        val suffix = if (total > 1) "_${index + 1}" else ""
        return "${safeUser}_$shortcode$suffix.$ext"
    }

    /** "name=value; …" for instagram.com from a Netscape cookies.txt. */
    fun cookieHeader(cookiesTxt: String): String =
        cookiesTxt.lineSequence()
            .map { it.removePrefix("#HttpOnly_") }
            .filter { it.isNotBlank() && !it.startsWith("#") }
            .map { it.split('\t') }
            .filter { it.size >= 7 && it[0].trimStart('.').lowercase() in setOf("instagram.com", "www.instagram.com") }
            .joinToString("; ") { "${it[5]}=${it[6]}" }

    /** Headers the engine sends to Instagram's CDN for the queued items. */
    fun downloadHeadersJson(): String =
        "{\"User-Agent\":\"$USER_AGENT\",\"Referer\":\"https://www.instagram.com/\"}"

    /** Every item, photos as the largest image and videos as the largest video. */
    fun items(post: Post): List<Item> {
        val picked = post.medias.mapNotNull { m ->
            best(m.candidates)?.let { it to extensionOf(it.url, if (m.isVideo) "mp4" else "jpg") }
        }
        return picked.mapIndexed { i, (c, ext) -> Item(c.url, fileName(post.user, post.shortcode, i, picked.size, ext)) }
    }

    /**
     * A post that is one video: its sizes as quality choices (each one a single MP4 with sound),
     * so the user picks, as for any other video. Null for photos and carousels.
     */
    fun videoFormats(post: Post): List<QualityOptions.Format>? {
        val m = post.medias.singleOrNull()?.takeIf { it.isVideo } ?: return null
        val headers = downloadHeadersJson()
        return m.candidates.map { c ->
            QualityOptions.Format(
                id = "ig-${c.width}x${c.height}", url = c.url, ext = "mp4", protocol = "https",
                width = c.width.takeIf { it > 0 }, height = c.height.takeIf { it > 0 }, fps = null, note = null,
                vcodec = null, acodec = null, sizeBytes = null, tbr = null, headersJson = headers,
            )
        }
    }

    fun title(post: Post): String = fileName(post.user, post.shortcode, 0, 1, "x").removeSuffix(".x")

    /** The post's items. Throws with a readable message when Instagram refuses (not signed in, private post). */
    fun fetchPost(postUrl: String, cookiesFile: File?, browserSession: String? = null): Post? {
        val code = shortcode(postUrl) ?: return null
        val cookies = browserSession?.takeIf { it.isNotBlank() }
            ?: cookiesFile?.takeIf { it.exists() }?.readText()?.let(::cookieHeader).orEmpty()
        val conn = URL("https://www.instagram.com/api/v1/media/${mediaId(code)}/info/").openConnection() as HttpURLConnection
        try {
            conn.connectTimeout = 15_000
            conn.readTimeout = 20_000
            conn.instanceFollowRedirects = false
            conn.setRequestProperty("User-Agent", USER_AGENT)
            conn.setRequestProperty("X-IG-App-ID", WEB_APP_ID)
            conn.setRequestProperty("Accept", "application/json")
            conn.setRequestProperty("Referer", "https://www.instagram.com/p/$code/")
            if (cookies.isNotEmpty()) {
                conn.setRequestProperty("Cookie", cookies)
                Regex("(?:^|; )csrftoken=([^;]+)").find(cookies)?.let { conn.setRequestProperty("X-CSRFToken", it.groupValues[1]) }
            }
            val status = conn.responseCode
            if (status != 200) {
                throw IllegalStateException(
                    if (status in 300..403) "ERROR: Instagram login required (HTTP $status). Use --cookies" else "ERROR: Instagram HTTP $status"
                )
            }
            val root = org.json.JSONObject(conn.inputStream.bufferedReader().use { it.readText() })
            val post = root.optJSONArray("items")?.optJSONObject(0) ?: return null
            val returnedCode = post.optString("code").ifEmpty { post.optString("shortcode") }
            if (returnedCode.isNotEmpty() && returnedCode != code) return null
            val user = post.optJSONObject("user")?.optString("username").orEmpty()
            val medias = post.optJSONArray("carousel_media")?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
                ?: listOf(post)
            return Post(user, code, medias.map { m ->
                val videos = m.optJSONArray("video_versions")?.let { candidatesOf(it) }.orEmpty()
                val direct = Candidate(m.optString("video_url"), m.optInt("original_width"), m.optInt("original_height"))
                val photos = m.optJSONObject("image_versions2")?.optJSONArray("candidates")?.let { candidatesOf(it) }
                val isVideo = m.optInt("media_type") == 2 || m.optBoolean("is_video")
                // Do not silently replace a Reel with its cover or renumber a partial carousel.
                selectMedia(isVideo, videos, direct, photos.orEmpty()) ?: return null
            })
        } finally {
            conn.disconnect()
        }
    }

    internal fun selectMedia(
        video: Boolean, versions: List<Candidate>, direct: Candidate, photos: List<Candidate>
    ): Media? {
        fun cdn(url: String): URI? {
            val uri = runCatching { URI(url) }.getOrNull() ?: return null
            val host = uri.host?.lowercase() ?: return null
            if (!host.endsWith(".cdninstagram.com") && !host.endsWith(".fbcdn.net")) return null
            return uri.takeIf { it.scheme == "https" && it.rawUserInfo == null && it.port in setOf(-1, 443) }
        }
        if (!video && versions.isEmpty() && direct.url.isBlank()) {
            val images = photos.filter { cdn(it.url) != null }
            return images.takeIf { it.isNotEmpty() }?.let { Media(false, it) }
        }
        val videos = (versions + direct).filter { candidate ->
            val uri = cdn(candidate.url) ?: return@filter false
            uri.path.endsWith(".mp4", true) && uri.query.orEmpty().split('&').none {
                it.substringBefore('=').lowercase() in setOf("bytestart", "byteend", "range")
            }
        }.distinctBy { it.url }
        return videos.takeIf { it.isNotEmpty() }?.let { Media(true, it) }
    }

    private fun candidatesOf(a: org.json.JSONArray): List<Candidate> =
        (0 until a.length()).mapNotNull { i ->
            val o = a.optJSONObject(i) ?: return@mapNotNull null
            val u = o.optString("url")
            if (u.isBlank()) null else Candidate(u, o.optInt("width"), o.optInt("height"))
        }
}
