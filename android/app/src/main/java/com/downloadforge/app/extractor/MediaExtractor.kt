package com.downloadforge.app.extractor

import android.content.Context
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLException
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.net.URI

/** What yt-dlp found for a link: a title and the qualities the user picks from. */
data class Probe(val url: String, val title: String, val options: List<QualityOptions.Option>)

object MediaExtractor {

    private val VIDEO_DOMAINS = listOf(
        "youtube.com",
        "youtu.be",
        "instagram.com",
        "facebook.com",
        "fb.watch",
        "tiktok.com",
        "x.com",
        "twitter.com"
    )

    fun isSupportedVideoUrl(url: String): Boolean {
        val host = try {
            URI(url).host?.lowercase() ?: ""
        } catch (_: Exception) {
            return false
        }
        return VIDEO_DOMAINS.any { domain ->
            host == domain || host.endsWith(".$domain")
        }
    }

    /**
     * Extracts direct media stream URL from supported video platforms (ADR-0004 parity).
     * yt-dlp only performs URL extraction; the DownloadForge Rust engine downloads the stream.
     */
    @Volatile var lastError: String? = null

    /** cookies.txt written by the sign-in screen; passed to yt-dlp when present. */
    @Volatile var cookiesFile: java.io.File? = null

    private fun hasCookies(): Boolean {
        val f = cookiesFile
        return f != null && f.exists() && f.length() > 40
    }

    fun cookiesOption(request: YoutubeDLRequest) {
        val f = cookiesFile
        if (f != null && f.exists() && f.length() > 40) request.addOption("--cookies", f.absolutePath)
    }
    @Volatile private var updatedThisProcess = false

    /**
     * Extracts formats via yt-dlp.
     * - If a cookies.txt session is rejected on a public video (e.g. expired/checkpointed Instagram
     *   cookie), retries once without --cookies so public reels still download.
     * - If yt-dlp says the site changed (stale extractor), updates yt-dlp once and retries.
     */
    fun probe(url: String, context: Context? = null): Probe? {
        val usedCookies = hasCookies()
        probeOnce(url, useCookies = usedCookies)?.let { return it }
        val firstErr = lastError.orEmpty()
        if (usedCookies && (RoutingRules.needsLogin(firstErr) || Regex("HTTP Error (401|403)").containsMatchIn(firstErr))) {
            probeOnce(url, useCookies = false)?.let { return it }
            // Preserve the first login error if cookieless also failed (genuinely private post)
            if (RoutingRules.needsLogin(firstErr)) lastError = firstErr
        }
        val err = lastError.orEmpty()
        if (BrowserLinks.videoPage(url)?.startsWith("https://x.com/") == true &&
            !RoutingRules.needsLogin(err) && !RoutingRules.isNetworkError(err) &&
            !Regex("401|403|429|protected|private", RegexOption.IGNORE_CASE).containsMatchIn(err)) {
            // Public posts can be available via yt-dlp's documented syndication
            // API even when the default lookup reports a missing endpoint.
            probeOnce(url, useCookies = false, syndication = true)?.let { return it }
        }
        if (context != null && !updatedThisProcess && Regex("Unable to extract|older than|nsig|signature", RegexOption.IGNORE_CASE).containsMatchIn(err)) {
            updatedThisProcess = true
            kotlinx.coroutines.runBlocking { updateExtractor(context) }
            probeOnce(url, useCookies = usedCookies)?.let { return it }
            if (usedCookies) probeOnce(url, useCookies = false)?.let { return it }
        }
        return null
    }

    /** Short, user-facing reason for the last failure. */
    fun friendlyError(): String = friendlyErrorFor(lastError)

    fun friendlyErrorFor(error: String?): String {
        val e = error.orEmpty()
        return when {
            RoutingRules.needsLogin(e) ->
                "This link needs you to be signed in: Settings → Sign in to sites"
            Regex("HTTP Error (403|429)").containsMatchIn(e) ->
                "The site refused the request right now (it limits automated access). Try again in a minute."
            Regex("Unable to extract|Unsupported URL", RegexOption.IGNORE_CASE).containsMatchIn(e) ->
                "Could not extract this video (site changed; try Update extractor in Settings)"
            Regex("ERROR:[^\n]*", RegexOption.IGNORE_CASE).find(e) != null ->
                Regex("ERROR:[^\n]*").find(e)!!.value.take(140)
            else -> "Video extraction failed for this link"
        }
    }

    /** yt-dlp's stdout, or [LookupTimeout.TimedOut] after [limitMs] (the process is killed). */
    private fun executeBounded(request: YoutubeDLRequest, limitMs: Long): String =
        LookupTimeout.run(limitMs, kill = { id -> YoutubeDL.getInstance().destroyProcessById(id) }) { id ->
            YoutubeDL.getInstance().execute(request, id).out
        }

    private fun probeOnce(url: String, useCookies: Boolean = true, syndication: Boolean = false): Probe? {
        lastError = null
        return try {
            val request = YoutubeDLRequest(url).apply {
                addOption("--no-playlist")
                if (syndication) addOption("--extractor-args", "twitter:api=syndication")
                // Only lists the formats; the user picks one. (A selector that matches nothing would fail here.)
                addOption("-f", "bv*+ba/b")
                addOption("--dump-single-json")
                addOption("--socket-timeout", LookupTimeout.SOCKET_TIMEOUT_S.toString())
                if (useCookies) cookiesOption(this)
            }
            // Raw JSON: the typed VideoInfo drops the per-format `cookies` that TikTok's CDN needs.
            val root = org.json.JSONObject(executeBounded(request, LookupTimeout.PROBE_LIMIT_MS).trim())
            val title = root.optString("title", "video").replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").trim().take(80).ifBlank { "video" }
            val list = root.optJSONArray("formats")
            val formats = if (list != null && list.length() > 0) {
                (0 until list.length()).mapNotNull { i -> list.optJSONObject(i)?.let { formatOf(it, root) } }
            } else {
                listOfNotNull(formatOf(root, root)) // extractors that return one file and no format list
            }
            if (android.util.Log.isLoggable("DFExtract", android.util.Log.DEBUG)) {
                for (i in 0 until (list?.length() ?: 0)) list!!.optJSONObject(i)?.let { o ->
                    android.util.Log.d("DFExtract", listOf("format_id", "ext", "protocol", "vcodec", "acodec", "height", "resolution", "video_ext", "format_note")
                        .joinToString(" ") { k -> "$k=" + (if (o.isNull(k)) "null" else o.opt(k)) })
                }
            }
            val options = QualityOptions.forPage(url, formats)
            if (options.isEmpty()) { lastError = "ERROR: no downloadable format"; return null }
            Probe(url, title, options)
        } catch (e: Exception) {
            lastError = e.message
            android.util.Log.e("DFExtract", "yt-dlp failed (${e.javaClass.simpleName})")
            null
        }
    }

    fun probePlaylist(url: String): PlaylistOptions.Playlist? {
        lastError = null
        return try {
            val request = YoutubeDLRequest(url).apply {
                addOption("--flat-playlist")
                addOption("--dump-single-json")
                addOption("--socket-timeout", LookupTimeout.SOCKET_TIMEOUT_S.toString())
                cookiesOption(this)
            }
            val root = org.json.JSONObject(executeBounded(request, LookupTimeout.PLAYLIST_LIMIT_MS).trim())
            val plId = root.optString("id", "")
            val title = root.optString("title", "Playlist").replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").trim().take(80).ifBlank { "Playlist" }
            val webUrl = root.optString("webpage_url", url)
            val entriesArr = root.optJSONArray("entries")
            val entries = mutableListOf<PlaylistOptions.Entry>()
            if (entriesArr != null) {
                for (i in 0 until minOf(entriesArr.length(), 5000)) {
                    val obj = entriesArr.optJSONObject(i) ?: continue
                    val eId = obj.optString("id", "")
                    val eTitle = obj.optString("title", "Video $i").replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").trim().take(80)
                    val eUrl = obj.optString("url", "").ifBlank { "https://www.youtube.com/watch?v=$eId" }
                    val dur = if (obj.has("duration") && !obj.isNull("duration")) obj.optDouble("duration") else null
                    val unavail = if (obj.has("unavailable_reason") && !obj.isNull("unavailable_reason")) obj.optString("unavailable_reason") else null
                    entries.add(PlaylistOptions.Entry(eId, eTitle, eUrl, dur, unavail))
                }
            }
            if (entries.isEmpty()) {
                lastError = "No entries found in playlist"
                return null
            }
            PlaylistOptions.Playlist(plId, title, webUrl, entries)
        } catch (e: Exception) {
            lastError = e.message
            android.util.Log.e("DFExtract", "yt-dlp playlist probe failed (${e.javaClass.simpleName})")
            null
        }
    }

    private fun formatOf(f: org.json.JSONObject, root: org.json.JSONObject): QualityOptions.Format? {
        val url = f.optString("url")
        if (url.isBlank()) return null
        val headers = org.json.JSONObject()
        (f.optJSONObject("http_headers") ?: root.optJSONObject("http_headers"))?.let { h ->
            h.keys().forEach { k -> headers.put(k, h.getString(k)) }
        }
        val cookies = f.optString("cookies").ifBlank { root.optString("cookies") }
        if (cookies.isNotBlank()) headers.put("Cookie", cookies)
        fun int(k: String) = if (f.has(k) && !f.isNull(k)) f.optInt(k).takeIf { it > 0 } else null
        fun dbl(k: String) = if (f.has(k) && !f.isNull(k)) f.optDouble(k).takeIf { !it.isNaN() && it > 0 } else null
        fun str(k: String) = if (f.has(k) && !f.isNull(k)) f.optString(k) else null
        val size = (dbl("filesize") ?: dbl("filesize_approx"))?.toLong()
        return QualityOptions.Format(
            id = f.optString("format_id"),
            url = url,
            ext = f.optString("ext", "mp4"),
            protocol = f.optString("protocol"),
            width = int("width"),
            height = int("height"),
            fps = dbl("fps"),
            note = str("format_note"),
            vcodec = str("vcodec"),
            acodec = str("acodec"),
            sizeBytes = size,
            tbr = dbl("tbr"),
            headersJson = headers.takeIf { it.length() > 0 }?.toString(),
            audioOnlyHint = str("resolution") == "audio only" || str("video_ext") == "none",
        )
    }

    data class UpdateResult(val success: Boolean, val message: String)

    suspend fun updateExtractor(context: Context): UpdateResult {
        return try {
            val status = YoutubeDL.getInstance().updateYoutubeDL(context, YoutubeDL.UpdateChannel.STABLE)
            when (status) {
                YoutubeDL.UpdateStatus.DONE -> UpdateResult(true, "yt-dlp updated successfully")
                YoutubeDL.UpdateStatus.ALREADY_UP_TO_DATE -> UpdateResult(true, "yt-dlp is already up to date")
                null -> UpdateResult(false, "Update returned null status")
            }
        } catch (e: Exception) {
            UpdateResult(false, "Update failed: ${e.message}")
        }
    }
}
