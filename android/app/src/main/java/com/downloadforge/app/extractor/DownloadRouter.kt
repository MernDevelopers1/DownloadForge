package com.downloadforge.app.extractor

import android.content.Context
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.service.YtDlpDownloadWorker

/**
 * One path for every link the user gives the app (share sheet or "Add"):
 *  1. a link that names a file → DownloadForge engine;
 *  2. otherwise yt-dlp extracts the stream (1000+ sites) → engine downloads it with yt-dlp's
 *     headers and cookies;
 *  3. the site refuses the engine (403/401/429) → yt-dlp downloads the file itself;
 *  4. yt-dlp does not know the site → plain engine download of the link (generic file);
 *  5. the site needs a login → tell the user to sign in (Settings → Sign in to sites).
 */
object DownloadRouter {
    sealed class Outcome(val message: String) {
        class EngineJob(val jobId: String, name: String) : Outcome("Downloading: $name")
        class YtDlp(url: String) : Outcome("Downloading with yt-dlp (see the notification)")
        class Failed(message: String) : Outcome(message)
    }

    fun route(
        context: Context,
        url: String,
        filename: String?,
        directory: String,
        connections: UInt,
        isPublicOnly: Boolean,
    ): Outcome {
        val engine = DownloadForgeApplication.instance.engine
        if (RoutingRules.isDirectFile(url)) {
            val id = engine.addDownloadWithHeaders(url, filename, directory, connections, isPublicOnly, null)
            return Outcome.EngineJob(id, filename ?: url.substringAfterLast('/').substringBefore('?'))
        }
        if (isPublicOnly && RoutingRules.isPrivateHost(url)) {
            // The engine refuses it with PolicyBlocked; yt-dlp must never see it.
            val id = engine.addDownloadWithHeaders(url, filename, directory, connections, true, null)
            return Outcome.EngineJob(id, filename ?: url)
        }
        val extracted = MediaExtractor.extractMedia(url, context)
        if (extracted == null) {
            val err = MediaExtractor.lastError
            return when {
                RoutingRules.needsLogin(err) -> Outcome.Failed(MediaExtractor.friendlyErrorFor(err))
                RoutingRules.unsupportedSite(err) && !MediaExtractor.isSupportedVideoUrl(url) -> {
                    val id = engine.addDownloadWithHeaders(url, filename, directory, connections, isPublicOnly, null)
                    Outcome.EngineJob(id, filename ?: url)
                }
                else -> {
                    // Extraction failed in our process; yt-dlp's own downloader sometimes still
                    // succeeds (other client, other format). It reports its own error if not.
                    YtDlpDownloadWorker.enqueue(context, url)
                    Outcome.YtDlp(url)
                }
            }
        }
        return try {
            val id = engine.addDownloadWithHeaders(
                extracted.streamUrl, filename ?: extracted.title, directory, connections, isPublicOnly, extracted.headersJson
            )
            Outcome.EngineJob(id, filename ?: extracted.title)
        } catch (e: Exception) {
            if (RoutingRules.engineRefused(e.message)) {
                YtDlpDownloadWorker.enqueue(context, url)
                Outcome.YtDlp(url)
            } else {
                throw e
            }
        }
    }
}
