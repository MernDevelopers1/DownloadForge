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
    fun extractMedia(url: String): ExtractedMedia? {
        return try {
            val request = YoutubeDLRequest(url).apply {
                addOption("--no-playlist")
                addOption("-f", "best[ext=mp4]/best")
            }
            val info = YoutubeDL.getInstance().getInfo(request)
            val streamUrl = info.url ?: return null
            val title = (info.title ?: "video").replace(Regex("[^a-zA-Z0-9._-]"), "_")
            val ext = info.ext ?: "mp4"

            // Forward referer / user-agent if available
            val headersJson = buildString {
                append("{")
                val parts = mutableListOf<String>()
                if (url.contains("youtube.com") || url.contains("youtu.be")) {
                    parts.add("\"Referer\":\"https://www.youtube.com/\"")
                } else if (url.contains("instagram.com")) {
                    parts.add("\"Referer\":\"https://www.instagram.com/\"")
                } else if (url.contains("tiktok.com")) {
                    parts.add("\"Referer\":\"https://www.tiktok.com/\"")
                }
                append(parts.joinToString(","))
                append("}")
            }.takeIf { it != "{}" }

            ExtractedMedia(
                streamUrl = streamUrl,
                title = "$title.$ext",
                ext = ext,
                headersJson = headersJson
            )
        } catch (e: Exception) {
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
