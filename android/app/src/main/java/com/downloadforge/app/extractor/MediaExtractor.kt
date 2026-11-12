package com.downloadforge.app.extractor

import android.content.Context
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLException
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.net.URI

data class ExtractedMedia(
    val streamUrl: String,
    val title: String,
    val ext: String,
    val headersJson: String? = null
)

object MediaExtractor {

    private val VIDEO_DOMAINS = listOf(
        "youtube.com",
        "youtu.be",
        "instagram.com",
        "facebook.com",
        "fb.watch",
        "tiktok.com"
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

    fun cookiesOption(request: YoutubeDLRequest) {
        val f = cookiesFile
        if (f != null && f.exists() && f.length() > 40) request.addOption("--cookies", f.absolutePath)
    }
    @Volatile private var updatedThisProcess = false

    /** Extracts; if yt-dlp says the site changed (stale extractor), updates yt-dlp once and retries. */
    fun extractMedia(url: String, context: Context? = null): ExtractedMedia? {
        extractOnce(url)?.let { return it }
        val err = lastError.orEmpty()
        if (context != null && !updatedThisProcess && Regex("Unable to extract|older than|nsig|signature", RegexOption.IGNORE_CASE).containsMatchIn(err)) {
            updatedThisProcess = true
            kotlinx.coroutines.runBlocking { updateExtractor(context) }
            return extractOnce(url)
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
            Regex("Unable to extract|Unsupported URL", RegexOption.IGNORE_CASE).containsMatchIn(e) ->
                "Could not extract this video (site changed; try Update extractor in Settings)"
            Regex("ERROR:[^\n]*", RegexOption.IGNORE_CASE).find(e) != null ->
                Regex("ERROR:[^\n]*").find(e)!!.value.take(140)
            else -> "Video extraction failed for this link"
        }
    }

    private fun extractOnce(url: String): ExtractedMedia? {
        lastError = null
        return try {
            val request = YoutubeDLRequest(url).apply {
                addOption("--no-playlist")
                addOption("-f", "best[ext=mp4]/best")
                addOption("--dump-single-json")
                cookiesOption(this)
            }
            // Raw JSON: the typed VideoInfo drops the per-format `cookies` that TikTok's CDN needs.
            val root = org.json.JSONObject(YoutubeDL.getInstance().execute(request).out.trim())
            val chosen = root.optJSONArray("requested_formats")?.optJSONObject(0)
                ?: root.optJSONArray("requested_downloads")?.optJSONObject(0)
                ?: root
            val streamUrl = chosen.optString("url").ifBlank { root.optString("url") }
            if (streamUrl.isBlank()) { lastError = "ERROR: no direct stream URL"; return null }
            val title = root.optString("title", "video").replace(Regex("[^a-zA-Z0-9._-]"), "_")
            val ext = chosen.optString("ext").ifBlank { root.optString("ext", "mp4") }

            val headers = org.json.JSONObject()
            (chosen.optJSONObject("http_headers") ?: root.optJSONObject("http_headers"))?.let { h ->
                h.keys().forEach { k -> headers.put(k, h.getString(k)) }
            }
            val cookies = chosen.optString("cookies").ifBlank { root.optString("cookies") }
            if (cookies.isNotBlank()) headers.put("Cookie", cookies)

            ExtractedMedia(
                streamUrl = streamUrl,
                title = "$title.$ext",
                ext = ext,
                headersJson = headers.takeIf { it.length() > 0 }?.toString()
            )
        } catch (e: Exception) {
            lastError = e.message
            android.util.Log.e("DFExtract", "yt-dlp failed for $url: ${e.message}", e)
            null
        }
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
